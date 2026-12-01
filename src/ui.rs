//! Cửa sổ cài đặt phong cách 2026 (tiến trình riêng: `unikey --settings`).
//! Mọi thay đổi được tự động lưu và báo cho tiến trình nền nạp lại.

use crate::iconart;
use crate::updater::{self, CheckOutcome, ReleaseManifest};
use crate::winutil::*;
use eframe::egui::{
    self, pos2, vec2, Align, Align2, Button, Color32, CursorIcon, FontFamily, FontId, Frame,
    Layout, Margin, Rect, Response, RichText, Rounding, Sense, Stroke, TextureHandle,
    TextureOptions, Ui,
};
use std::ptr::null;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime};
use unikey_rs::{Charset, Hotkey, Macro, Method, Settings};
use windows_sys::Win32::Foundation::CloseHandle;
use windows_sys::Win32::UI::WindowsAndMessaging::{
    FindWindowW, IsIconic, SetForegroundWindow, ShowWindow, SW_RESTORE,
};

// ---------------------------------------------------------------- theme

#[derive(Clone, Copy)]
struct Theme {
    bg: Color32,
    card: Color32,
    inset: Color32,
    thumb: Color32,
    hover: Color32,
    border: Color32,
    border_subtle: Color32,
    text: Color32,
    sub: Color32,
    muted: Color32,
    accent: Color32,
    accent_soft: Color32,
    ok: Color32,
    ok_soft: Color32,
    warn: Color32,
    danger_hover: Color32,
    shadow: egui::epaint::Shadow,
}

impl Theme {
    fn new(dark: bool) -> Self {
        let c = Color32::from_rgb;
        if dark {
            Self {
                bg: c(17, 18, 22),
                card: c(25, 27, 34),
                inset: c(19, 21, 27),
                thumb: c(38, 41, 52),
                hover: c(34, 37, 48),
                border: c(40, 43, 55),
                border_subtle: c(32, 35, 45),
                text: c(242, 244, 248),
                sub: c(142, 149, 165),
                muted: c(94, 100, 116),
                accent: c(240, 68, 56),
                accent_soft: Color32::from_rgba_unmultiplied(240, 68, 56, 36),
                ok: c(34, 197, 94),
                ok_soft: Color32::from_rgba_unmultiplied(34, 197, 94, 28),
                warn: c(245, 158, 11),
                danger_hover: Color32::from_rgba_unmultiplied(240, 68, 56, 40),
                shadow: egui::epaint::Shadow {
                    offset: vec2(0.0, 4.0),
                    blur: 14.0,
                    spread: 0.0,
                    color: Color32::from_black_alpha(64),
                },
            }
        } else {
            Self {
                bg: c(244, 245, 248),
                card: c(255, 255, 255),
                inset: c(235, 238, 244),
                thumb: c(255, 255, 255),
                hover: c(228, 232, 240),
                border: c(225, 229, 237),
                border_subtle: c(238, 240, 245),
                text: c(20, 23, 31),
                sub: c(96, 103, 120),
                muted: c(139, 147, 164),
                accent: c(223, 41, 43),
                accent_soft: Color32::from_rgba_unmultiplied(223, 41, 43, 22),
                ok: c(22, 163, 74),
                ok_soft: Color32::from_rgba_unmultiplied(22, 163, 74, 22),
                warn: c(217, 119, 6),
                danger_hover: Color32::from_rgba_unmultiplied(223, 41, 43, 28),
                shadow: egui::epaint::Shadow {
                    offset: vec2(0.0, 2.0),
                    blur: 10.0,
                    spread: 0.0,
                    color: Color32::from_black_alpha(14),
                },
            }
        }
    }
}

fn semibold() -> FontFamily {
    FontFamily::Name("semibold".into())
}

fn bold() -> FontFamily {
    FontFamily::Name("bold".into())
}

fn setup_fonts(ctx: &egui::Context) {
    let mut fonts = egui::FontDefinitions::default();
    let dir = std::env::var("WINDIR").unwrap_or_else(|_| "C:\\Windows".into());
    let load = |name: &str| std::fs::read(format!("{dir}\\Fonts\\{name}")).ok();

    let mut regular: Vec<String> = fonts
        .families
        .get(&FontFamily::Proportional)
        .cloned()
        .unwrap_or_default();
    if let Some(d) = load("segoeui.ttf") {
        fonts
            .font_data
            .insert("segoe".into(), egui::FontData::from_owned(d));
        regular.insert(0, "segoe".into());
        fonts
            .families
            .insert(FontFamily::Proportional, regular.clone());
    }

    let mut semi_list = regular.clone();
    if let Some(d) = load("seguisb.ttf").or_else(|| load("segoeuib.ttf")) {
        fonts
            .font_data
            .insert("segoe_sb".into(), egui::FontData::from_owned(d));
        semi_list.insert(0, "segoe_sb".into());
    }
    fonts.families.insert(semibold(), semi_list);

    let mut bold_list = regular;
    if let Some(d) = load("segoeuib.ttf") {
        fonts
            .font_data
            .insert("segoe_b".into(), egui::FontData::from_owned(d));
        bold_list.insert(0, "segoe_b".into());
    }
    fonts.families.insert(bold(), bold_list);

    let mut mono: Vec<String> = fonts
        .families
        .get(&FontFamily::Monospace)
        .cloned()
        .unwrap_or_default();
    if fonts.font_data.contains_key("segoe") {
        mono.insert(0, "segoe".into());
    }
    if let Some(d) = load("CascadiaMono.ttf").or_else(|| load("consola.ttf")) {
        fonts
            .font_data
            .insert("mono_ui".into(), egui::FontData::from_owned(d));
        mono.insert(0, "mono_ui".into());
    }
    fonts.families.insert(FontFamily::Monospace, mono);

    ctx.set_fonts(fonts);
}

fn apply_theme(ctx: &egui::Context, dark: bool) {
    let t = Theme::new(dark);
    let mut v = if dark {
        egui::Visuals::dark()
    } else {
        egui::Visuals::light()
    };
    v.panel_fill = t.bg;
    v.window_fill = t.card;
    v.extreme_bg_color = t.inset;
    v.faint_bg_color = t.hover;
    v.selection.bg_fill = t.accent_soft;
    v.selection.stroke = Stroke::new(1.0_f32, t.accent);

    let r = Rounding::same(8.0);
    for w in [
        &mut v.widgets.noninteractive,
        &mut v.widgets.inactive,
        &mut v.widgets.hovered,
        &mut v.widgets.active,
        &mut v.widgets.open,
    ] {
        w.rounding = r;
        w.fg_stroke = Stroke::new(1.0_f32, t.text);
    }
    v.widgets.noninteractive.bg_stroke = Stroke::new(1.0_f32, t.border);
    v.widgets.inactive.bg_fill = t.inset;
    v.widgets.inactive.weak_bg_fill = t.inset;
    v.widgets.inactive.bg_stroke = Stroke::new(1.0_f32, t.border);
    v.widgets.hovered.weak_bg_fill = t.hover;
    v.widgets.hovered.bg_stroke = Stroke::new(1.0_f32, t.sub);
    v.widgets.active.weak_bg_fill = t.hover;
    v.widgets.active.bg_stroke = Stroke::new(1.0_f32, t.accent);
    v.widgets.open.weak_bg_fill = t.hover;

    let mut style = (*ctx.style()).clone();
    style.visuals = v;
    style.spacing.item_spacing = vec2(8.0, 6.0);
    style.spacing.button_padding = vec2(10.0, 5.0);
    style.spacing.interact_size.y = 28.0;
    style.spacing.scroll.bar_width = 5.0;
    style.spacing.scroll.floating = true;

    use egui::TextStyle::*;
    style
        .text_styles
        .insert(Body, FontId::new(13.0, FontFamily::Proportional));
    style
        .text_styles
        .insert(Button, FontId::new(13.0, semibold()));
    style
        .text_styles
        .insert(Small, FontId::new(11.5, FontFamily::Proportional));
    style.text_styles.insert(Heading, FontId::new(16.0, bold()));
    style
        .text_styles
        .insert(Monospace, FontId::new(12.0, FontFamily::Monospace));
    ctx.set_style(style);
}

// ------------------------------------------------------------ vector icons

#[derive(Clone, Copy)]
enum Icon {
    ShieldCheck,
    ToneMark,
    HudPill,
    Bolt,
    Keyboard,
    Close,
    Refresh,
    AppWindow,
    External,
}

fn paint_icon(painter: &egui::Painter, center: egui::Pos2, size: f32, icon: Icon, color: Color32) {
    let s = size * 0.5;
    let stroke = Stroke::new(1.45_f32, color);
    let p = |dx: f32, dy: f32| pos2(center.x + dx * s, center.y + dy * s);

    match icon {
        Icon::ShieldCheck => {
            painter.line_segment([p(0.0, -0.86), p(0.74, -0.52)], stroke);
            painter.line_segment([p(0.74, -0.52), p(0.68, 0.16)], stroke);
            painter.line_segment([p(0.68, 0.16), p(0.0, 0.86)], stroke);
            painter.line_segment([p(0.0, 0.86), p(-0.68, 0.16)], stroke);
            painter.line_segment([p(-0.68, 0.16), p(-0.74, -0.52)], stroke);
            painter.line_segment([p(-0.74, -0.52), p(0.0, -0.86)], stroke);
            painter.line_segment([p(-0.30, 0.04), p(-0.06, 0.30)], stroke);
            painter.line_segment([p(-0.06, 0.30), p(0.36, -0.22)], stroke);
        }
        Icon::ToneMark => {
            // Dấu huyền + vòng cung chữ a cách điệu
            painter.line_segment([p(-0.24, -0.84), p(0.16, -0.48)], stroke);
            painter.circle_stroke(p(-0.04, 0.24), s * 0.44, stroke);
            painter.line_segment([p(0.40, -0.18), p(0.40, 0.68)], stroke);
        }
        Icon::HudPill => {
            let r = Rect::from_center_size(center, vec2(size * 0.94, size * 0.54));
            painter.rect_stroke(r, Rounding::same(size * 0.27), stroke);
            painter.circle_filled(p(-0.36, 0.0), s * 0.22, color);
            painter.line_segment([p(-0.02, 0.0), p(0.48, 0.0)], stroke);
        }
        Icon::Bolt => {
            let pts = [
                p(0.14, -0.86),
                p(-0.50, 0.06),
                p(0.04, 0.06),
                p(-0.14, 0.86),
                p(0.52, -0.08),
                p(-0.02, -0.08),
                p(0.14, -0.86),
            ];
            for w in pts.windows(2) {
                painter.line_segment([w[0], w[1]], stroke);
            }
        }
        Icon::Keyboard => {
            let r = Rect::from_center_size(center, vec2(size * 0.96, size * 0.64));
            painter.rect_stroke(r, Rounding::same(2.5), stroke);
            for dx in [-0.46, 0.0, 0.46] {
                painter.circle_filled(p(dx, -0.22), 0.9, color);
            }
            painter.line_segment([p(-0.42, 0.24), p(0.42, 0.24)], stroke);
        }
        Icon::Close => {
            let cr = Stroke::new(1.6_f32, color);
            painter.line_segment([p(-0.48, -0.48), p(0.48, 0.48)], cr);
            painter.line_segment([p(0.48, -0.48), p(-0.48, 0.48)], cr);
        }
        Icon::Refresh => {
            let pts = [
                p(0.62, -0.28),
                p(0.32, -0.66),
                p(-0.18, -0.68),
                p(-0.62, -0.34),
                p(-0.68, 0.16),
                p(-0.36, 0.60),
                p(0.16, 0.68),
                p(0.58, 0.40),
            ];
            for w in pts.windows(2) {
                painter.line_segment([w[0], w[1]], stroke);
            }
            painter.line_segment([p(0.64, -0.26), p(0.66, -0.72)], stroke);
            painter.line_segment([p(0.64, -0.26), p(0.20, -0.22)], stroke);
        }
        Icon::AppWindow => {
            let r = Rect::from_center_size(center, vec2(size * 0.88, size * 0.74));
            painter.rect_stroke(r, Rounding::same(2.5), stroke);
            painter.line_segment(
                [
                    pos2(r.left(), center.y - s * 0.26),
                    pos2(r.right(), center.y - s * 0.26),
                ],
                stroke,
            );
        }
        Icon::External => {
            let thin = Stroke::new(1.3_f32, color);
            painter.line_segment([p(-0.45, 0.45), p(0.48, -0.48)], thin);
            painter.line_segment([p(-0.08, -0.48), p(0.48, -0.48)], thin);
            painter.line_segment([p(0.48, -0.48), p(0.48, 0.08)], thin);
        }
    }
}

// -------------------------------------------------------------- widgets

fn section_header(ui: &mut Ui, t: &Theme, text: &str, right: impl FnOnce(&mut Ui)) {
    ui.horizontal(|ui| {
        ui.label(
            RichText::new(text)
                .size(11.5)
                .family(semibold())
                .color(t.sub),
        );
        ui.with_layout(Layout::right_to_left(Align::Center), right);
    });
    ui.add_space(2.0);
}

fn card(ui: &mut Ui, t: &Theme, pad: Margin, add: impl FnOnce(&mut Ui)) {
    Frame::none()
        .fill(t.card)
        .rounding(Rounding::same(12.0))
        .stroke(Stroke::new(1.0_f32, t.border))
        .shadow(t.shadow)
        .inner_margin(pad)
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            add(ui);
        });
}

fn hairline(ui: &mut Ui, t: &Theme) {
    let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 1.0), Sense::hover());
    ui.painter().rect_filled(r, Rounding::ZERO, t.border_subtle);
}

fn icon_badge(ui: &mut Ui, t: &Theme, icon: Icon) {
    let (r, _) = ui.allocate_exact_size(vec2(26.0, 26.0), Sense::hover());
    ui.painter().rect_filled(r, Rounding::same(7.0), t.inset);
    paint_icon(ui.painter(), r.center(), 13.0, icon, t.sub);
}

fn option_row(
    ui: &mut Ui,
    t: &Theme,
    icon: Icon,
    name: &str,
    desc: &str,
    control: impl FnOnce(&mut Ui),
) {
    ui.allocate_ui_with_layout(
        vec2(ui.available_width(), 40.0),
        Layout::left_to_right(Align::Center),
        |ui| {
            icon_badge(ui, t, icon);
            ui.add_space(2.0);
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.y = 0.0;
                ui.label(
                    RichText::new(name)
                        .size(13.0)
                        .family(semibold())
                        .color(t.text),
                );
                ui.label(RichText::new(desc).size(11.0).color(t.sub));
            });
            ui.with_layout(Layout::right_to_left(Align::Center), control);
        },
    );
}

fn toggle_switch(ui: &mut Ui, on: &mut bool, t: &Theme) -> Response {
    let (rect, mut resp) = ui.allocate_exact_size(vec2(42.0, 24.0), Sense::click());
    if resp.clicked() {
        *on = !*on;
        resp.mark_changed();
    }
    let k = ui.ctx().animate_bool_with_time_and_easing(
        resp.id,
        *on,
        0.16,
        egui::emath::easing::cubic_out,
    );
    let off_fill = if ui.visuals().dark_mode {
        Color32::from_rgb(48, 52, 66)
    } else {
        Color32::from_rgb(198, 204, 216)
    };
    let bg = off_fill.lerp_to_gamma(t.accent, k);
    ui.painter().rect_filled(rect, Rounding::same(12.0), bg);
    if !*on {
        ui.painter()
            .rect_stroke(rect, Rounding::same(12.0), Stroke::new(1.0_f32, t.border));
    }
    let cx = egui::lerp(rect.left() + 12.0..=rect.right() - 12.0, k);
    ui.painter().circle_filled(
        pos2(cx, rect.center().y + 0.8),
        8.5,
        Color32::from_black_alpha(32),
    );
    ui.painter()
        .circle_filled(pos2(cx, rect.center().y), 8.5, Color32::WHITE);
    resp.on_hover_cursor(CursorIcon::PointingHand)
}

/// Bộ chọn ngang trượt mượt (pill indicator).
fn segmented_inline<T: Copy + PartialEq>(
    ui: &mut Ui,
    id_salt: &str,
    t: &Theme,
    value: &mut T,
    items: &[(T, &str)],
    total_width: f32,
) {
    let (rect, _) = ui.allocate_exact_size(vec2(total_width, 30.0), Sense::hover());
    ui.painter().rect(
        rect,
        Rounding::same(9.0),
        t.inset,
        Stroke::new(1.0_f32, t.border_subtle),
    );
    let n = items.len().max(1) as f32;
    let seg_w = (total_width - 4.0) / n;
    let active_idx = items.iter().position(|(v, _)| v == value).unwrap_or(0);
    let anim_x =
        ui.ctx()
            .animate_value_with_time(ui.id().with((id_salt, "slide")), active_idx as f32, 0.14);

    let thumb_rect = Rect::from_min_size(
        pos2(rect.left() + 2.0 + seg_w * anim_x, rect.top() + 2.0),
        vec2(seg_w, 26.0),
    );
    ui.painter().rect(
        thumb_rect,
        Rounding::same(7.0),
        t.thumb,
        Stroke::new(1.0_f32, t.border),
    );

    for (i, (v, label)) in items.iter().enumerate() {
        let r = Rect::from_min_size(
            pos2(rect.left() + 2.0 + seg_w * i as f32, rect.top() + 2.0),
            vec2(seg_w, 26.0),
        );
        let resp = ui.interact(r, ui.id().with((id_salt, i)), Sense::click());
        let sel = *value == *v;
        if !sel && resp.hovered() {
            ui.painter()
                .rect_filled(r.shrink(1.0), Rounding::same(6.0), t.hover);
        }
        ui.painter().text(
            r.center(),
            Align2::CENTER_CENTER,
            label,
            FontId::new(
                12.0,
                if sel {
                    semibold()
                } else {
                    FontFamily::Proportional
                },
            ),
            if sel { t.text } else { t.sub },
        );
        if resp.on_hover_cursor(CursorIcon::PointingHand).clicked() {
            *value = *v;
        }
    }
}

/// Thanh điều hướng tab chính với viên thuốc trượt.
fn nav_bar(ui: &mut Ui, t: &Theme, tab: &mut Tab, macros_len: usize, apps_len: usize) {
    let labels = [
        (Tab::General, "Chung".to_string()),
        (
            Tab::Macros,
            if macros_len > 0 {
                format!("Gõ tắt · {macros_len}")
            } else {
                "Gõ tắt".into()
            },
        ),
        (
            Tab::Apps,
            if apps_len > 0 {
                format!("Ứng dụng · {apps_len}")
            } else {
                "Ứng dụng".into()
            },
        ),
        (Tab::Rules, "Quy tắc".to_string()),
    ];
    let w = ui.available_width();
    let (rect, _) = ui.allocate_exact_size(vec2(w, 34.0), Sense::hover());
    ui.painter().rect(
        rect,
        Rounding::same(10.0),
        t.inset,
        Stroke::new(1.0_f32, t.border),
    );

    let seg_w = (w - 6.0) / labels.len() as f32;
    let active_idx = labels.iter().position(|(tb, _)| tb == tab).unwrap_or(0);
    let anim = ui
        .ctx()
        .animate_value_with_time(ui.id().with("nav_slide"), active_idx as f32, 0.16);
    let pill = Rect::from_min_size(
        pos2(rect.left() + 3.0 + seg_w * anim, rect.top() + 3.0),
        vec2(seg_w, 28.0),
    );
    ui.painter().rect(
        pill,
        Rounding::same(7.5),
        t.thumb,
        Stroke::new(1.0_f32, t.border),
    );

    for (i, (tb, label)) in labels.iter().enumerate() {
        let r = Rect::from_min_size(
            pos2(rect.left() + 3.0 + seg_w * i as f32, rect.top() + 3.0),
            vec2(seg_w, 28.0),
        );
        let resp = ui.interact(r, ui.id().with(("nav", i)), Sense::click());
        let sel = *tab == *tb;
        if !sel && resp.hovered() {
            ui.painter()
                .rect_filled(r.shrink(1.0), Rounding::same(7.0), t.hover);
        }
        ui.painter().text(
            r.center(),
            Align2::CENTER_CENTER,
            label,
            FontId::new(
                12.5,
                if sel {
                    semibold()
                } else {
                    FontFamily::Proportional
                },
            ),
            if sel { t.text } else { t.sub },
        );
        if resp.on_hover_cursor(CursorIcon::PointingHand).clicked() {
            *tab = *tb;
        }
    }
}

fn hotkey_short(h: Hotkey) -> &'static str {
    match h {
        Hotkey::CtrlShift => "Ctrl+Shift",
        Hotkey::AltZ => "Alt+Z",
        Hotkey::CtrlSpace => "Ctrl+Space",
        Hotkey::None => "Tắt",
    }
}

fn keycap_chip(ui: &mut Ui, t: &Theme, label: &str, selected: bool) -> Response {
    let font = FontId::new(11.5, semibold());
    let text_w = ui.fonts(|f| {
        f.layout_no_wrap(label.into(), font.clone(), t.text)
            .size()
            .x
    });
    let size = vec2(text_w + 14.0, 26.0);
    let (rect, resp) = ui.allocate_exact_size(size, Sense::click());
    let (fill, stroke, fg) = if selected {
        (t.accent_soft, Stroke::new(1.1_f32, t.accent), t.accent)
    } else if resp.hovered() {
        (t.hover, Stroke::new(1.0_f32, t.sub), t.text)
    } else {
        (t.inset, Stroke::new(1.0_f32, t.border), t.sub)
    };
    ui.painter().rect(rect, Rounding::same(7.0), fill, stroke);
    if !selected {
        // Gờ đáy tạo cảm giác phím bấm vật lý nhẹ
        ui.painter().line_segment(
            [
                pos2(rect.left() + 4.0, rect.bottom() - 1.5),
                pos2(rect.right() - 4.0, rect.bottom() - 1.5),
            ],
            Stroke::new(1.0_f32, t.border_subtle),
        );
    }
    ui.painter()
        .text(rect.center(), Align2::CENTER_CENTER, label, font, fg);
    resp.on_hover_cursor(CursorIcon::PointingHand)
}

fn suggestion_chip(ui: &mut Ui, t: &Theme, text: &str) -> Response {
    let font = FontId::new(11.5, FontFamily::Monospace);
    let text_w = ui.fonts(|f| f.layout_no_wrap(text.into(), font.clone(), t.text).size().x);
    let (rect, resp) = ui.allocate_exact_size(vec2(text_w + 16.0, 26.0), Sense::click());
    let (fill, stroke, fg) = if resp.hovered() {
        (t.accent_soft, Stroke::new(1.0_f32, t.accent), t.text)
    } else {
        (t.inset, Stroke::new(1.0_f32, t.border), t.sub)
    };
    ui.painter().rect(rect, Rounding::same(7.0), fill, stroke);
    ui.painter()
        .text(rect.center(), Align2::CENTER_CENTER, text, font, fg);
    resp.on_hover_cursor(CursorIcon::PointingHand)
}

fn accent_button(ui: &mut Ui, t: &Theme, text: &str) -> Response {
    ui.add(
        Button::new(
            RichText::new(text)
                .color(Color32::WHITE)
                .size(12.5)
                .family(semibold()),
        )
        .fill(t.accent)
        .stroke(Stroke::NONE)
        .min_size(vec2(0.0, 28.0))
        .rounding(Rounding::same(8.0)),
    )
    .on_hover_cursor(CursorIcon::PointingHand)
}

fn icon_action_btn(ui: &mut Ui, t: &Theme, icon: Icon, tip: &str, danger: bool) -> Response {
    let (rect, resp) = ui.allocate_exact_size(vec2(26.0, 26.0), Sense::click());
    if resp.hovered() {
        ui.painter().rect_filled(
            rect,
            Rounding::same(7.0),
            if danger { t.danger_hover } else { t.hover },
        );
    }
    let col = if resp.hovered() {
        if danger {
            t.accent
        } else {
            t.text
        }
    } else {
        t.sub
    };
    paint_icon(ui.painter(), rect.center(), 12.0, icon, col);
    resp.on_hover_text(tip)
        .on_hover_cursor(CursorIcon::PointingHand)
}

// ------------------------------------------------------------------ app

#[derive(Clone, Copy, PartialEq, Eq)]
enum Tab {
    General,
    Macros,
    Apps,
    Rules,
}

#[derive(Clone)]
enum UpdateUiState {
    Idle,
    Checking,
    UpToDate,
    Available(ReleaseManifest),
    Downloading(String),
    ReadyToRestart(std::path::PathBuf),
    Error(String),
}

struct App {
    s: Settings,
    saved: Settings,
    dirty_since: Option<Instant>,
    saved_at: Option<Instant>,
    tab: Tab,
    mtime: Option<SystemTime>,
    last_poll: Instant,
    chrome_dark: Option<bool>,
    autostart: bool,
    macro_key: String,
    macro_text: String,
    new_exclude: String,
    running: Vec<String>,
    test: String,
    logo_v: TextureHandle,
    logo_e: TextureHandle,
    update_state: Arc<Mutex<UpdateUiState>>,
    settings_mutex: usize,
}

fn config_mtime() -> Option<SystemTime> {
    Settings::path()
        .and_then(|p| std::fs::metadata(p).ok())
        .and_then(|m| m.modified().ok())
}

impl App {
    fn new(ctx: &egui::Context, settings_mutex: usize) -> Self {
        let tex = |name: &str, vi: bool| {
            let img = egui::ColorImage::from_rgba_unmultiplied([96, 96], &iconart::render(96, vi));
            ctx.load_texture(name, img, TextureOptions::LINEAR)
        };
        let s = Settings::load();
        let auto_check = s.auto_update;
        let app = Self {
            saved: s.clone(),
            s,
            dirty_since: None,
            saved_at: None,
            tab: Tab::General,
            mtime: config_mtime(),
            last_poll: Instant::now(),
            chrome_dark: None,
            autostart: autostart_enabled(),
            macro_key: String::new(),
            macro_text: String::new(),
            new_exclude: String::new(),
            running: running_apps(),
            test: String::new(),
            logo_v: tex("logo_v", true),
            logo_e: tex("logo_e", false),
            update_state: Arc::new(Mutex::new(UpdateUiState::Idle)),
            settings_mutex,
        };
        if auto_check {
            app.start_check_update(ctx, false);
        }
        app
    }

    fn start_check_update(&self, ctx: &egui::Context, manual: bool) {
        let Ok(mut st) = self.update_state.lock() else {
            return;
        };
        if matches!(
            *st,
            UpdateUiState::Checking
                | UpdateUiState::Downloading(_)
                | UpdateUiState::ReadyToRestart(_)
        ) {
            return;
        }
        *st = UpdateUiState::Checking;
        drop(st);

        let state = Arc::clone(&self.update_state);
        let repo = self.s.effective_repo().to_string();
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let next = match updater::check_latest(&repo) {
                Ok(CheckOutcome::Available(m)) => UpdateUiState::Available(m),
                Ok(CheckOutcome::UpToDate) => UpdateUiState::UpToDate,
                Ok(CheckOutcome::NoReleaseYet) => {
                    if manual {
                        UpdateUiState::UpToDate
                    } else {
                        UpdateUiState::Idle
                    }
                }
                Err(e) => {
                    if manual {
                        UpdateUiState::Error(e)
                    } else {
                        UpdateUiState::Idle
                    }
                }
            };
            if let Ok(mut guard) = state.lock() {
                *guard = next;
            }
            ctx.request_repaint();
        });
    }

    fn start_download_update(&self, ctx: &egui::Context, manifest: ReleaseManifest) {
        let Ok(mut st) = self.update_state.lock() else {
            return;
        };
        if matches!(
            *st,
            UpdateUiState::Downloading(_) | UpdateUiState::ReadyToRestart(_)
        ) {
            return;
        }
        *st = UpdateUiState::Downloading(manifest.version.clone());
        drop(st);

        let state = Arc::clone(&self.update_state);
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let next = match updater::download_and_stage(&manifest) {
                Ok(exe) => UpdateUiState::ReadyToRestart(exe),
                Err(e) => UpdateUiState::Error(e),
            };
            if let Ok(mut guard) = state.lock() {
                *guard = next;
            }
            ctx.request_repaint();
        });
    }

    /// Nhận thay đổi từ bên ngoài (ví dụ phím tắt bật/tắt ở tiến trình nền).
    fn poll_external(&mut self) {
        if self.last_poll.elapsed() < Duration::from_millis(500) {
            return;
        }
        self.last_poll = Instant::now();
        let m = config_mtime();
        if m != self.mtime && self.dirty_since.is_none() {
            self.mtime = m;
            let disk = Settings::load();
            if disk != self.s {
                self.saved = disk.clone();
                self.s = disk;
            }
        }
    }

    fn autosave(&mut self, ctx: &egui::Context) {
        if self.s == self.saved {
            self.dirty_since = None;
            return;
        }
        let since = *self.dirty_since.get_or_insert_with(Instant::now);
        if since.elapsed() >= Duration::from_millis(250) {
            if self.s.save().is_ok() {
                self.saved = self.s.clone();
                self.mtime = config_mtime();
                self.saved_at = Some(Instant::now());
                post_to_daemon(WM_RELOAD);
            }
            self.dirty_since = None;
        } else {
            ctx.request_repaint_after(Duration::from_millis(70));
        }
    }

    fn add_exclude(&mut self, raw: &str) {
        if let Some(n) = normalize_exe_name(raw) {
            if !self
                .s
                .excluded_apps
                .iter()
                .any(|a| a.eq_ignore_ascii_case(&n))
            {
                self.s.excluded_apps.push(n);
            }
        }
    }

    fn commit_macro(&mut self) -> bool {
        let key = self.macro_key.trim().to_string();
        let text = self.macro_text.trim().to_string();
        if key.is_empty() || text.is_empty() {
            return false;
        }
        if let Some(existing) = self
            .s
            .macros
            .iter_mut()
            .find(|m| m.key.eq_ignore_ascii_case(&key))
        {
            existing.key = key;
            existing.text = text;
        } else {
            self.s.macros.push(Macro { key, text });
        }
        self.macro_key.clear();
        self.macro_text.clear();
        true
    }

    // ---- header: Hero Status Card + thanh tab trượt

    fn header(&mut self, ui: &mut Ui, t: &Theme) {
        let stroke_col = if self.s.enabled {
            t.border.lerp_to_gamma(t.accent, 0.35)
        } else {
            t.border
        };
        Frame::none()
            .fill(t.card)
            .rounding(Rounding::same(14.0))
            .stroke(Stroke::new(1.0_f32, stroke_col))
            .shadow(t.shadow)
            .inner_margin(Margin::symmetric(14.0, 10.0))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal(|ui| {
                    let tex = if self.s.enabled {
                        &self.logo_v
                    } else {
                        &self.logo_e
                    };
                    ui.image((tex.id(), vec2(36.0, 36.0)));
                    ui.add_space(4.0);
                    ui.vertical(|ui| {
                        ui.spacing_mut().item_spacing.y = 2.0;
                        ui.horizontal(|ui| {
                            ui.label(
                                RichText::new("Unikey-rs")
                                    .size(15.0)
                                    .family(bold())
                                    .color(t.text),
                            );
                            let (badge_txt, badge_bg, badge_fg) = if self.s.enabled {
                                ("● Tiếng Việt", t.ok_soft, t.ok)
                            } else {
                                ("○ English", t.inset, t.sub)
                            };
                            Frame::none()
                                .fill(badge_bg)
                                .rounding(Rounding::same(99.0))
                                .inner_margin(Margin::symmetric(7.0, 1.5))
                                .show(ui, |ui| {
                                    ui.label(
                                        RichText::new(badge_txt)
                                            .size(10.5)
                                            .family(semibold())
                                            .color(badge_fg),
                                    );
                                });
                        });
                        let subtitle = if self.s.enabled {
                            let m = if self.s.method == Method::Vni {
                                "VNI"
                            } else {
                                "Telex"
                            };
                            let hk = hotkey_short(self.s.hotkey);
                            format!("{m} · {} · Phím tắt {hk}", self.s.charset.label())
                        } else {
                            format!("Đang tạm tắt · {} để bật lại", hotkey_short(self.s.hotkey))
                        };
                        ui.label(RichText::new(subtitle).size(11.5).color(t.sub));
                    });
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        toggle_switch(ui, &mut self.s.enabled, t);
                    });
                });
            });

        ui.add_space(8.0);
        nav_bar(
            ui,
            t,
            &mut self.tab,
            self.s.macros.len(),
            self.s.excluded_apps.len(),
        );
        ui.add_space(8.0);
    }

    // ---- tab Chung

    fn tab_general(&mut self, ui: &mut Ui, t: &Theme) {
        // Card 1: Kiểu gõ, Bảng mã, Phím tắt
        card(ui, t, Margin::symmetric(14.0, 2.0), |ui| {
            ui.spacing_mut().item_spacing.y = 0.0;

            ui.allocate_ui_with_layout(
                vec2(ui.available_width(), 42.0),
                Layout::left_to_right(Align::Center),
                |ui| {
                    ui.vertical(|ui| {
                        ui.spacing_mut().item_spacing.y = 0.0;
                        ui.label(
                            RichText::new("Kiểu gõ")
                                .size(13.0)
                                .family(semibold())
                                .color(t.text),
                        );
                        let hint = if self.s.method == Method::Vni {
                            "Vie6t5 → Việt"
                        } else {
                            "Vieetj → Việt"
                        };
                        ui.label(RichText::new(hint).size(11.0).monospace().color(t.sub));
                    });
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        segmented_inline(
                            ui,
                            "method",
                            t,
                            &mut self.s.method,
                            &[(Method::Telex, "Telex"), (Method::Vni, "VNI")],
                            132.0,
                        );
                    });
                },
            );
            hairline(ui, t);

            ui.allocate_ui_with_layout(
                vec2(ui.available_width(), 42.0),
                Layout::left_to_right(Align::Center),
                |ui| {
                    ui.vertical(|ui| {
                        ui.spacing_mut().item_spacing.y = 0.0;
                        ui.label(
                            RichText::new("Bảng mã")
                                .size(13.0)
                                .family(semibold())
                                .color(t.text),
                        );
                        let (note, col) = if self.s.charset == Charset::Unicode {
                            ("Chuẩn quốc tế", t.sub)
                        } else {
                            ("Cần phông .VnTime / VNI", t.warn)
                        };
                        ui.label(RichText::new(note).size(11.0).color(col));
                    });
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        segmented_inline(
                            ui,
                            "charset",
                            t,
                            &mut self.s.charset,
                            &[
                                (Charset::Unicode, Charset::Unicode.label()),
                                (Charset::Tcvn3, Charset::Tcvn3.label()),
                                (Charset::VniWindows, Charset::VniWindows.label()),
                            ],
                            194.0,
                        );
                    });
                },
            );
            hairline(ui, t);

            ui.allocate_ui_with_layout(
                vec2(ui.available_width(), 42.0),
                Layout::left_to_right(Align::Center),
                |ui| {
                    ui.label(
                        RichText::new("Phím tắt")
                            .size(13.0)
                            .family(semibold())
                            .color(t.text),
                    );
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        ui.spacing_mut().item_spacing.x = 4.0;
                        for h in Hotkey::ALL.into_iter().rev() {
                            if keycap_chip(ui, t, hotkey_short(h), self.s.hotkey == h).clicked() {
                                self.s.hotkey = h;
                            }
                        }
                    });
                },
            );
        });

        ui.add_space(8.0);

        // Card 2: Tuỳ chọn thông minh
        card(ui, t, Margin::symmetric(14.0, 2.0), |ui| {
            ui.spacing_mut().item_spacing.y = 0.0;
            option_row(
                ui,
                t,
                Icon::ShieldCheck,
                "Kiểm tra chính tả",
                "Giữ nguyên từ tiếng Anh (github, window…)",
                |ui| {
                    toggle_switch(ui, &mut self.s.spell_check, t);
                },
            );
            hairline(ui, t);
            option_row(
                ui,
                t,
                Icon::ToneMark,
                "Đặt dấu kiểu cũ",
                "hòa, thùy thay vì hoà, thuỷ",
                |ui| {
                    toggle_switch(ui, &mut self.s.old_tone, t);
                },
            );
            hairline(ui, t);
            option_row(
                ui,
                t,
                Icon::HudPill,
                "HUD chuyển chế độ",
                "Hiện nhãn nổi mượt ở cạnh dưới màn hình",
                |ui| {
                    toggle_switch(ui, &mut self.s.show_toast, t);
                },
            );
            hairline(ui, t);
            option_row(
                ui,
                t,
                Icon::Bolt,
                "Khởi động cùng Windows",
                "Tự động chạy nền khi mở máy",
                |ui| {
                    if toggle_switch(ui, &mut self.autostart, t).changed() {
                        set_autostart(self.autostart);
                    }
                },
            );
            hairline(ui, t);
            option_row(
                ui,
                t,
                Icon::Refresh,
                "Tự động cập nhật",
                "Tự kiểm tra và nâng cấp bản mới từ GitHub",
                |ui| {
                    toggle_switch(ui, &mut self.s.auto_update, t);
                },
            );
        });

        ui.add_space(8.0);

        // Card 3: Ô gõ thử nhanh
        let test_id = ui.make_persistent_id("quick_test_input");
        let focused = ui.memory(|m| m.has_focus(test_id));
        Frame::none()
            .fill(t.card)
            .rounding(Rounding::same(11.0))
            .stroke(Stroke::new(
                1.0_f32,
                if focused { t.accent } else { t.border },
            ))
            .shadow(t.shadow)
            .inner_margin(Margin::symmetric(12.0, 5.0))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.allocate_ui_with_layout(
                    vec2(ui.available_width(), 28.0),
                    Layout::left_to_right(Align::Center),
                    |ui| {
                        let (ir, _) = ui.allocate_exact_size(vec2(18.0, 18.0), Sense::hover());
                        paint_icon(
                            ui.painter(),
                            ir.center(),
                            14.0,
                            Icon::Keyboard,
                            if focused { t.accent } else { t.sub },
                        );
                        let clear_w = if self.test.is_empty() { 0.0 } else { 30.0 };
                        let edit_w = (ui.available_width() - clear_w - 6.0).max(80.0);
                        ui.add(
                            egui::TextEdit::singleline(&mut self.test)
                                .id(test_id)
                                .frame(false)
                                .desired_width(edit_w)
                                .hint_text(if self.s.charset == Charset::Unicode {
                                    "Gõ thử tại đây: Xin chaof Vieetj Nam…"
                                } else {
                                    "Bảng mã cũ: chữ gõ ở đây sẽ hiện ký tự Latin-1"
                                }),
                        );
                        if !self.test.is_empty() {
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                if icon_action_btn(ui, t, Icon::Close, "Xoá chữ thử", false)
                                    .clicked()
                                {
                                    self.test.clear();
                                }
                            });
                        }
                    },
                );
            });
    }

    // ---- tab Gõ tắt

    fn tab_macros(&mut self, ui: &mut Ui, t: &Theme) {
        section_header(ui, t, "THÊM GÕ TẮT NHANH", |_| {});
        let key_id = ui.make_persistent_id("macro_key_input");
        let text_id = ui.make_persistent_id("macro_text_input");

        card(ui, t, Margin::symmetric(12.0, 8.0), |ui| {
            let mut submit = false;
            ui.horizontal(|ui| {
                let k_resp = ui.add(
                    egui::TextEdit::singleline(&mut self.macro_key)
                        .id(key_id)
                        .font(egui::TextStyle::Monospace)
                        .desired_width(82.0)
                        .margin(vec2(8.0, 6.0))
                        .hint_text("tks"),
                );
                self.macro_key.retain(|c| !c.is_whitespace());
                ui.label(RichText::new("→").color(t.sub));
                let w = (ui.available_width() - 80.0).max(90.0);
                let t_resp = ui.add(
                    egui::TextEdit::singleline(&mut self.macro_text)
                        .id(text_id)
                        .desired_width(w)
                        .margin(vec2(8.0, 6.0))
                        .hint_text("cảm ơn"),
                );
                let enter = (k_resp.lost_focus() || t_resp.lost_focus())
                    && ui.input(|i| i.key_pressed(egui::Key::Enter));
                if enter || accent_button(ui, t, "+ Thêm").clicked() {
                    submit = true;
                }
            });
            if submit && self.commit_macro() {
                ui.memory_mut(|m| m.request_focus(key_id));
            }
        });

        ui.add_space(10.0);
        section_header(ui, t, "DANH SÁCH ĐÃ LƯU (NHẤN SPACE ĐỂ MỞ RỘNG)", |_| {});

        let mut remove: Option<usize> = None;
        if self.s.macros.is_empty() {
            card(ui, t, Margin::symmetric(14.0, 14.0), |ui| {
                ui.label(
                    RichText::new("Chưa có gõ tắt nào. Bấm thử mẫu dưới đây để thêm nhanh:")
                        .size(12.0)
                        .color(t.sub),
                );
                ui.add_space(8.0);
                ui.horizontal_wrapped(|ui| {
                    for (k, v) in [("tks", "cảm ơn"), ("dc", "được"), ("vn", "Việt Nam")] {
                        if suggestion_chip(ui, t, &format!("+ {k} → {v}")).clicked() {
                            self.s.macros.push(Macro {
                                key: k.into(),
                                text: v.into(),
                            });
                        }
                    }
                });
            });
        } else {
            card(ui, t, Margin::symmetric(12.0, 2.0), |ui| {
                ui.spacing_mut().item_spacing.y = 0.0;
                let w = (ui.available_width() - 82.0 - 20.0 - 30.0 - 20.0).max(90.0);
                for (i, m) in self.s.macros.iter_mut().enumerate() {
                    if i > 0 {
                        hairline(ui, t);
                    }
                    ui.allocate_ui_with_layout(
                        vec2(ui.available_width(), 40.0),
                        Layout::left_to_right(Align::Center),
                        |ui| {
                            ui.add(
                                egui::TextEdit::singleline(&mut m.key)
                                    .font(egui::TextStyle::Monospace)
                                    .desired_width(82.0)
                                    .margin(vec2(7.0, 4.0))
                                    .hint_text("từ tắt"),
                            );
                            m.key.retain(|c| !c.is_whitespace());
                            ui.label(RichText::new("→").color(t.sub));
                            ui.add(
                                egui::TextEdit::singleline(&mut m.text)
                                    .desired_width(w)
                                    .margin(vec2(7.0, 4.0))
                                    .hint_text("nội dung"),
                            );
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                if icon_action_btn(ui, t, Icon::Close, "Xoá gõ tắt", true).clicked()
                                {
                                    remove = Some(i);
                                }
                            });
                        },
                    );
                }
            });
        }

        if let Some(i) = remove {
            self.s.macros.remove(i);
        }
    }

    // ---- tab Ứng dụng

    fn tab_apps(&mut self, ui: &mut Ui, t: &Theme) {
        let mut remove: Option<usize> = None;
        let mut to_add: Option<String> = None;

        section_header(ui, t, "THÊM THEO TÊN TIẾN TRÌNH", |_| {});
        card(ui, t, Margin::symmetric(12.0, 8.0), |ui| {
            ui.horizontal(|ui| {
                let w = (ui.available_width() - 78.0).max(100.0);
                let resp = ui.add(
                    egui::TextEdit::singleline(&mut self.new_exclude)
                        .font(egui::TextStyle::Monospace)
                        .desired_width(w)
                        .margin(vec2(8.0, 6.0))
                        .hint_text("game.exe hoặc code"),
                );
                let enter = resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                if (enter || accent_button(ui, t, "+ Thêm").clicked())
                    && !self.new_exclude.trim().is_empty()
                {
                    to_add = Some(std::mem::take(&mut self.new_exclude));
                }
            });
        });

        ui.add_space(10.0);
        section_header(ui, t, "ĐANG MỞ TRÊN MÁY (BẤM ĐỂ THÊM)", |ui| {
            if icon_action_btn(ui, t, Icon::Refresh, "Làm mới danh sách", false).clicked() {
                self.running = running_apps();
            }
        });
        card(ui, t, Margin::symmetric(12.0, 10.0), |ui| {
            let candidates: Vec<&String> = self
                .running
                .iter()
                .filter(|a| {
                    !self
                        .s
                        .excluded_apps
                        .iter()
                        .any(|x| x.eq_ignore_ascii_case(a))
                })
                .collect();
            if candidates.is_empty() {
                ui.label(
                    RichText::new("Tất cả ứng dụng đang mở đã nằm trong danh sách hoặc chưa phát hiện cửa sổ.")
                        .size(11.5)
                        .color(t.sub),
                );
            } else {
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing = vec2(6.0, 6.0);
                    for app in candidates {
                        if suggestion_chip(ui, t, &format!("+ {app}")).clicked() {
                            to_add = Some(app.clone());
                        }
                    }
                });
            }
        });

        ui.add_space(10.0);
        section_header(ui, t, "TỰ TẮT BỘ GÕ TRONG", |_| {});
        if self.s.excluded_apps.is_empty() {
            card(ui, t, Margin::symmetric(14.0, 12.0), |ui| {
                ui.label(
                    RichText::new(
                        "Chưa có ứng dụng ngoại lệ. Chọn nhanh ở trên khi muốn tắt gõ Việt trong Game, IDE, Terminal…",
                    )
                    .size(12.0)
                    .color(t.sub),
                );
            });
        } else {
            card(ui, t, Margin::symmetric(12.0, 2.0), |ui| {
                ui.spacing_mut().item_spacing.y = 0.0;
                for (i, a) in self.s.excluded_apps.iter().enumerate() {
                    if i > 0 {
                        hairline(ui, t);
                    }
                    ui.allocate_ui_with_layout(
                        vec2(ui.available_width(), 38.0),
                        Layout::left_to_right(Align::Center),
                        |ui| {
                            icon_badge(ui, t, Icon::AppWindow);
                            ui.add_space(2.0);
                            ui.label(RichText::new(a).size(12.5).monospace().color(t.text));
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                if icon_action_btn(ui, t, Icon::Close, "Bỏ loại trừ", true)
                                    .clicked()
                                {
                                    remove = Some(i);
                                }
                            });
                        },
                    );
                }
            });
        }

        if let Some(i) = remove {
            self.s.excluded_apps.remove(i);
        }
        if let Some(a) = to_add {
            self.add_exclude(&a);
        }
    }

    // ---- tab Quy tắc (--tab about / rules)

    fn tab_rules(&self, ui: &mut Ui, t: &Theme) {
        section_header(ui, t, "BẢNG QUY TẮC GÕ TELEX & VNI", |_| {});
        card(ui, t, Margin::symmetric(14.0, 6.0), |ui| {
            egui::Grid::new("rules_grid")
                .num_columns(3)
                .spacing([12.0, 4.0])
                .show(ui, |ui| {
                    ui.allocate_ui_with_layout(
                        vec2(138.0, 18.0),
                        Layout::left_to_right(Align::Center),
                        |ui| {
                            ui.set_min_width(138.0);
                            ui.label(
                                RichText::new("Dấu / Chữ")
                                    .size(11.0)
                                    .family(semibold())
                                    .color(t.muted),
                            );
                        },
                    );
                    ui.allocate_ui_with_layout(
                        vec2(126.0, 18.0),
                        Layout::left_to_right(Align::Center),
                        |ui| {
                            ui.set_min_width(126.0);
                            ui.label(
                                RichText::new("Telex")
                                    .size(11.0)
                                    .family(semibold())
                                    .color(t.muted),
                            );
                        },
                    );
                    ui.label(
                        RichText::new("VNI")
                            .size(11.0)
                            .family(semibold())
                            .color(t.muted),
                    );
                    ui.end_row();

                    let rows = [
                        ("Sắc · Huyền · Hỏi", "s  f  r", "1  2  3"),
                        ("Ngã · Nặng · Xoá", "x  j  z", "4  5  0"),
                        ("Mũ  â  ê  ô", "aa  ee  oo", "6"),
                        ("Trăng  ă", "aw", "8"),
                        ("Móc  ơ  ư", "ow  uw  (w=ư)", "7"),
                        ("Chữ  đ", "dd", "9"),
                    ];
                    for (what, telex, vni) in rows {
                        ui.label(RichText::new(what).size(12.5).color(t.text));
                        rule_pill(ui, t, telex);
                        rule_pill(ui, t, vni);
                        ui.end_row();
                    }
                });
        });

        ui.add_space(6.0);
        section_header(ui, t, "MẸO & THÔNG TIN", |_| {});
        card(ui, t, Margin::symmetric(14.0, 7.0), |ui| {
            ui.spacing_mut().item_spacing.y = 3.5;
            ui.label(
                RichText::new("• Hoàn tác dấu: Gõ lặp lại phím dấu (aaa → aa, ass → as).")
                    .size(11.5)
                    .color(t.sub),
            );
            ui.label(
                RichText::new("• Tự động nhường phím khi chuyển bố cục Nga, Nhật, Hàn…")
                    .size(11.5)
                    .color(t.sub),
            );
            ui.label(
                RichText::new("• Hook bàn phím và UI tách tiến trình, gõ phím 0ms trễ.")
                    .size(11.5)
                    .color(t.sub),
            );
            ui.label(
                RichText::new("• Cần quyền Administrator nếu muốn gõ trong ứng dụng Admin.")
                    .size(11.5)
                    .color(t.sub),
            );
        });
    }
}

fn rule_pill(ui: &mut Ui, t: &Theme, text: &str) {
    Frame::none()
        .fill(t.inset)
        .rounding(Rounding::same(6.0))
        .stroke(Stroke::new(1.0_f32, t.border_subtle))
        .inner_margin(Margin::symmetric(7.0, 1.5))
        .show(ui, |ui| {
            ui.label(RichText::new(text).size(11.5).monospace().color(t.text));
        });
}

impl eframe::App for App {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        let dark = ctx.style().visuals.dark_mode;
        let t = Theme::new(dark);
        if self.chrome_dark != Some(dark) {
            apply_theme(ctx, dark);
            if sync_window_chrome(
                SETTINGS_TITLE,
                dark,
                [t.bg.r(), t.bg.g(), t.bg.b()],
                [t.text.r(), t.text.g(), t.text.b()],
            ) {
                self.chrome_dark = Some(dark);
            }
        }
        self.poll_external();
        let upd_snapshot = self
            .update_state
            .lock()
            .map(|g| g.clone())
            .unwrap_or(UpdateUiState::Idle);
        if let UpdateUiState::ReadyToRestart(exe) = &upd_snapshot {
            if self.s != self.saved {
                let _ = self.s.save();
            }
            post_to_daemon(WM_QUIT_DAEMON);
            if self.settings_mutex != 0 {
                unsafe {
                    CloseHandle(self.settings_mutex as _);
                }
                self.settings_mutex = 0;
            }
            let _ = std::process::Command::new(exe).arg("--restart").spawn();
            let _ = std::process::Command::new(exe)
                .args(["--settings", "--restart"])
                .spawn();
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            return;
        }

        egui::TopBottomPanel::bottom("footer")
            .frame(
                Frame::none()
                    .fill(t.bg)
                    .inner_margin(Margin::symmetric(16.0, 6.0)),
            )
            .show_separator_line(false)
            .show(ctx, |ui| {
                let rect = ui.max_rect();
                ui.painter().hline(
                    (rect.left() - 16.0)..=(rect.right() + 16.0),
                    rect.top() - 6.0,
                    Stroke::new(1.0_f32, t.border_subtle),
                );
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new(format!("v{}", env!("CARGO_PKG_VERSION")))
                            .size(11.0)
                            .color(t.muted),
                    );
                    match &upd_snapshot {
                        UpdateUiState::Idle => {
                            if ui
                                .add(
                                    Button::new(
                                        RichText::new("·  Kiểm tra cập nhật")
                                            .size(11.0)
                                            .color(t.sub),
                                    )
                                    .frame(false),
                                )
                                .on_hover_cursor(CursorIcon::PointingHand)
                                .clicked()
                            {
                                self.start_check_update(ctx, true);
                            }
                        }
                        UpdateUiState::Checking => {
                            ui.label(RichText::new("·  Đang kiểm tra…").size(11.0).color(t.sub));
                        }
                        UpdateUiState::UpToDate => {
                            ui.label(RichText::new("·  ✓ Bản mới nhất").size(11.0).color(t.ok));
                        }
                        UpdateUiState::Available(m) => {
                            let btn = ui
                                .add(
                                    Button::new(
                                        RichText::new(format!("⬆ Cập nhật v{}", m.version))
                                            .size(10.5)
                                            .family(semibold())
                                            .color(Color32::WHITE),
                                    )
                                    .fill(t.accent)
                                    .stroke(Stroke::NONE)
                                    .rounding(Rounding::same(99.0))
                                    .min_size(vec2(0.0, 20.0)),
                                )
                                .on_hover_cursor(CursorIcon::PointingHand);
                            let btn = if m.notes.trim().is_empty() {
                                btn.on_hover_text("Bấm để tải và tự động cài bản mới")
                            } else {
                                btn.on_hover_text(m.notes.trim())
                            };
                            if btn.clicked() {
                                self.start_download_update(ctx, m.clone());
                            }
                        }
                        UpdateUiState::Downloading(ver) => {
                            ui.label(
                                RichText::new(format!("·  Đang tải v{ver}…"))
                                    .size(11.0)
                                    .color(t.sub),
                            );
                        }
                        UpdateUiState::ReadyToRestart(_) => {
                            ui.label(
                                RichText::new("·  Đang khởi động lại…")
                                    .size(11.0)
                                    .color(t.ok),
                            );
                        }
                        UpdateUiState::Error(msg) => {
                            if ui
                                .add(
                                    Button::new(
                                        RichText::new("·  Lỗi cập nhật (thử lại)")
                                            .size(11.0)
                                            .color(t.warn),
                                    )
                                    .frame(false),
                                )
                                .on_hover_text(msg)
                                .on_hover_cursor(CursorIcon::PointingHand)
                                .clicked()
                            {
                                self.start_check_update(ctx, true);
                            }
                        }
                    }
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if let Some(p) = Settings::path() {
                            let resp = ui
                                .add(
                                    Button::new(
                                        RichText::new("Thư mục cấu hình").size(11.0).color(t.sub),
                                    )
                                    .frame(false),
                                )
                                .on_hover_cursor(CursorIcon::PointingHand);
                            let (ir, _) = ui.allocate_exact_size(vec2(12.0, 12.0), Sense::hover());
                            paint_icon(
                                ui.painter(),
                                ir.center(),
                                10.0,
                                Icon::External,
                                if resp.hovered() { t.text } else { t.muted },
                            );
                            if resp.clicked() {
                                if let Some(dir) = p.parent() {
                                    let _ = std::fs::create_dir_all(dir);
                                    let _ = std::process::Command::new("explorer").arg(dir).spawn();
                                }
                            }
                        }
                        if let Some(at) = self.saved_at {
                            if at.elapsed() < Duration::from_millis(1600) {
                                ui.label(RichText::new("✓ Đã lưu").size(11.0).color(t.ok));
                                ctx.request_repaint_after(Duration::from_millis(250));
                            } else {
                                self.saved_at = None;
                            }
                        }
                    });
                });
            });

        egui::CentralPanel::default()
            .frame(
                Frame::none()
                    .fill(t.bg)
                    .inner_margin(Margin::symmetric(16.0, 12.0)),
            )
            .show(ctx, |ui| {
                self.header(ui, &t);
                egui::ScrollArea::vertical()
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        match self.tab {
                            Tab::General => self.tab_general(ui, &t),
                            Tab::Macros => self.tab_macros(ui, &t),
                            Tab::Apps => self.tab_apps(ui, &t),
                            Tab::Rules => self.tab_rules(ui, &t),
                        }
                        ui.add_space(4.0);
                    });
            });

        self.autosave(ctx);
        ctx.request_repaint_after(Duration::from_millis(500));
    }
}

impl Drop for App {
    fn drop(&mut self) {
        if self.settings_mutex != 0 {
            unsafe {
                CloseHandle(self.settings_mutex as _);
            }
            self.settings_mutex = 0;
        }
    }
}

fn bring_existing_to_front() {
    unsafe {
        let h = FindWindowW(null(), wide(SETTINGS_TITLE).as_ptr());
        if h as usize != 0 {
            if IsIconic(h) != 0 {
                ShowWindow(h, SW_RESTORE);
            }
            SetForegroundWindow(h);
        }
    }
}

pub fn run(tab: Option<&str>, restart: bool) {
    let tab = match tab {
        Some("macros") => Tab::Macros,
        Some("apps") => Tab::Apps,
        Some("about") | Some("rules") => Tab::Rules,
        _ => Tab::General,
    };
    let Some(settings_mutex) = acquire_mutex_with_retry("Local\\UnikeyRsSettings", restart) else {
        if !restart {
            bring_existing_to_front();
        }
        return;
    };
    let icon = egui::IconData {
        rgba: iconart::render(64, true),
        width: 64,
        height: 64,
    };
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title(SETTINGS_TITLE)
            .with_inner_size([420.0, 626.0])
            .with_min_inner_size([384.0, 500.0])
            .with_icon(icon),
        centered: true,
        ..Default::default()
    };
    let _ = eframe::run_native(
        SETTINGS_TITLE,
        options,
        Box::new(move |cc| {
            setup_fonts(&cc.egui_ctx);
            let dark = cc.egui_ctx.style().visuals.dark_mode;
            apply_theme(&cc.egui_ctx, dark);
            let mut app = App::new(&cc.egui_ctx, settings_mutex);
            app.tab = tab;
            Ok(Box::new(app))
        }),
    );
}
