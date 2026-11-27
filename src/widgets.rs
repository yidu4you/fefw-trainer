// SPDX-License-Identifier: GPL-3.0-only
// Based on EmblemWeave (c) 2026 XiON, commit c48c9400ba1d445a9e772f6622d23d058a404913.
// Modified by etree, 2026-11. See NOTICE.md for the list of changes.

//! Selected original EmblemWeave widgets, GPL-3.0-only.
use crate::theme::{self,alpha,Palette};
use eframe::egui::{self,Color32,CornerRadius,Margin,Pos2,Rect,Sense,Stroke,StrokeKind,Vec2};
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tone {
    Neutral,
    Accent,
    Ok,
    Warn,
    Bad,
}

impl Tone {
    pub fn colour(self, p: &Palette) -> Color32 {
        match self {
            Tone::Neutral => p.body,
            Tone::Accent => p.accent_hi,
            Tone::Ok => p.ok,
            Tone::Warn => p.warn,
            Tone::Bad => p.bad,
        }
    }
}


pub fn tracked(ui: &mut egui::Ui, text: &str, size: f32, colour: Color32, tracking: f32) -> egui::Response {
    let text = crate::i18n::tr(text);
    let mut job = egui::text::LayoutJob::single_section(
        text,
        egui::TextFormat {
            font_id: theme::semibold(size),
            color: colour,
            extra_letter_spacing: tracking,
            ..Default::default()
        },
    );
    job.wrap.max_width = f32::INFINITY;
    let galley = ui.fonts(|f| f.layout_job(job));
    // A tracked label must not paint past the panel it lives in (the rail's
    // wordmark at a narrow width), so the row is clamped to what is available
    // and the glyphs beyond it are clipped rather than spilling.
    let room = ui.available_width().max(1.0);
    let total = galley.size().x.min(room);
    let (rect, response) = ui.allocate_exact_size(Vec2::new(total.max(1.0), size * 1.7), Sense::hover());
    let clip = rect.intersect(ui.clip_rect());
    ui.painter().with_clip_rect(clip).galley(
        Pos2::new(rect.left(), rect.center().y - galley.size().y / 2.0),
        galley,
        colour,
    );
    response
}

pub fn eyebrow(ui: &mut egui::Ui, p: &Palette, text: &str) {
    ui.label(crate::i18n::text(text).font(theme::semibold(22.0)).color(p.ink));
}

pub fn page_header(ui: &mut egui::Ui, p: &Palette, title: &str, subtitle: &str) {
    ui.add_space(theme::SPACE_M);
    theme::headline(ui, title, 25.0, p.ink);
    ui.add_space(2.0);
    ui.label(crate::i18n::text(subtitle).size(12.5).color(p.body));
    ui.add_space(theme::SPACE_S);
    let r = ui.available_rect_before_wrap();
    ui.painter().hline(r.x_range(), r.top(), Stroke::new(1.0_f32, p.line));
    ui.add_space(theme::SPACE_M - 2.0);
}

pub fn section<R>(ui: &mut egui::Ui, p: &Palette, title: &str, add: impl FnOnce(&mut egui::Ui) -> R) -> R {
    let face = ui.painter().add(egui::Shape::Noop);
    let r = card_frame(p, Margin::symmetric(24, 22))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            if !title.is_empty() {
                eyebrow(ui, p, title);
                ui.add_space(theme::SPACE_S);
            }
            add(ui)
        });
    // The face is painted under the content once the card's size is known.
    ui.painter().set(face, card_face(r.response.rect, p));
    ui.add_space(theme::SPACE_M);
    r.inner
}

pub fn card_frame(p: &Palette, margin: Margin) -> egui::Frame {
    egui::Frame::new()
        .fill(p.surface)
        .stroke(Stroke::new(1.0_f32, p.line))
        .corner_radius(theme::CARD)
        
        .inner_margin(margin)
}

pub fn card_face(r: Rect, p: &Palette) -> egui::Shape {
    let radius = theme::CARD;
    let top = Rect::from_min_max(r.min + Vec2::new(26.0, 1.0), Pos2::new(r.max.x - 26.0, r.min.y + 2.0));
    egui::Shape::Vec(vec![
        gradient_shape(r.shrink(1.0), radius.nw as f32 - 1.0, alpha(p.accent, 7), Color32::TRANSPARENT),
        egui::Shape::rect_filled(top, CornerRadius::same(1), alpha(Color32::WHITE, 14)),
    ])
}

pub fn pill(ui: &mut egui::Ui, p: &Palette, text: &str, tone: Tone) -> egui::Response {
    let c = tone.colour(p);
    egui::Frame::new()
        .fill(alpha(c, 30))
        .stroke(Stroke::new(1.0_f32, alpha(c, 90)))
        .corner_radius(CornerRadius::same(255))
        .inner_margin(Margin::symmetric(11, 4))
        .show(ui, |ui| ui.label(crate::i18n::text(text).font(theme::semibold(14.0)).color(c)))
        .response
}

pub fn status_line(ui: &mut egui::Ui, p: &Palette, tone: Tone, label: &str, detail: &str) {
    ui.horizontal_wrapped(|ui| {
        let (r, _) = ui.allocate_exact_size(Vec2::splat(10.0), Sense::hover());
        ui.painter().circle_filled(r.center(), 4.0, tone.colour(p));
        ui.label(crate::i18n::text(label).font(theme::semibold(13.5)).color(p.ink));
        ui.label(crate::i18n::text(detail).size(13.0).color(p.body));
    });
}

pub fn gradient_fill(painter: &egui::Painter, rect: Rect, radius: f32, top: Color32, bottom: Color32) {
    painter.add(gradient_shape(rect, radius, top, bottom));
}

pub fn gradient_shape(rect: Rect, radius: f32, top: Color32, bottom: Color32) -> egui::Shape {
    let (w, h) = (rect.width().max(0.0), rect.height().max(0.0));
    if w < 0.5 || h < 0.5 {
        return egui::Shape::Noop;
    }
    let r = radius.min(w * 0.5).min(h * 0.5).max(0.0);
    let cols = ((w / 3.0).ceil() as usize).clamp(8, 160);
    let shade = |y: f32| lerp(top, bottom, ((y - rect.top()) / h).clamp(0.0, 1.0));
    // Where the rectangle's edge sits at this x, after the corner arc.
    let edge = |x: f32| -> (f32, f32) {
        let dx = (x - rect.left()).min(rect.right() - x).max(0.0);
        if r <= 0.5 || dx >= r {
            (rect.top(), rect.bottom())
        } else {
            let dy = (r * r - (r - dx) * (r - dx)).max(0.0).sqrt();
            (rect.top() + r - dy, rect.bottom() - r + dy)
        }
    };
    let mut mesh = egui::Mesh::default();
    for i in 0..=cols {
        let x = rect.left() + w * i as f32 / cols as f32;
        let (y0, y1) = edge(x);
        mesh.colored_vertex(Pos2::new(x, y0), shade(y0));
        mesh.colored_vertex(Pos2::new(x, y1), shade(y1));
    }
    for i in 0..cols as u32 {
        let a = i * 2;
        mesh.add_triangle(a, a + 1, a + 2);
        mesh.add_triangle(a + 1, a + 3, a + 2);
    }
    egui::Shape::mesh(mesh)
}

fn button_core(ui: &mut egui::Ui, p: &Palette, text: &str, enabled: bool, primary: bool) -> egui::Response {
    let text = crate::i18n::tr(text);
    const HEIGHT: f32 = 34.0;
    let font = theme::semibold(13.0);
    let galley = ui.painter().layout_no_wrap(text.to_owned(), font, p.ink);
    let size = Vec2::new(galley.size().x + if primary { 38.0 } else { 28.0 }, HEIGHT);
    let sense = if enabled { Sense::click() } else { Sense::hover() };
    let (rect, response) = ui.allocate_exact_size(size, sense);
    if ui.is_rect_visible(rect) {
        let hover = ui.ctx().animate_bool(response.id.with("hover"), enabled && response.hovered());
        let pressed = enabled && response.is_pointer_button_down_on();
        let radius = theme::RADIUS_PILL;
        let painter = ui.painter();
        if !enabled {
            painter.rect_filled(rect, CornerRadius::same(radius), alpha(Color32::WHITE, 4));
            painter.rect_stroke(rect, CornerRadius::same(radius), Stroke::new(1.0_f32, p.line), StrokeKind::Inside);
            painter.galley_with_override_text_color(rect.center() - galley.size() / 2.0, galley, alpha(p.muted, 200));
            return response;
        }
        if primary {
            let base = if pressed {
                p.accent_deep
            } else if hover > 0.0 {
                lerp(p.accent, p.accent_hover, hover)
            } else {
                p.accent
            };
            painter.rect_filled(rect, CornerRadius::same(radius), base);
            gradient_fill(
                painter,
                Rect::from_min_max(rect.min, Pos2::new(rect.max.x, rect.center().y)),
                radius as f32,
                alpha(Color32::WHITE, (18.0 + 12.0 * hover) as u8),
                Color32::TRANSPARENT,
            );
            painter.rect_stroke(rect, CornerRadius::same(radius), Stroke::new(1.0_f32, alpha(Color32::WHITE, 36)), StrokeKind::Inside);
        } else {
            let base = lerp(p.panel_hi, lerp(p.panel_hi, p.accent, 0.22), hover);
            painter.rect_filled(rect, CornerRadius::same(radius), base);
            painter.rect_stroke(
                rect,
                CornerRadius::same(radius),
                Stroke::new(1.0_f32, lerp(p.line_strong, p.accent, hover * 0.8)),
                StrokeKind::Inside,
            );
        }
        if response.has_focus() {
            painter.rect_stroke(rect.expand(2.0), CornerRadius::same(radius + 2), Stroke::new(1.5_f32, p.accent_hi), StrokeKind::Outside);
        }
        let ink = if primary { p.on_accent } else { p.ink };
        painter.galley_with_override_text_color(rect.center() - galley.size() / 2.0, galley, ink);
    }
    if enabled {
        response.on_hover_cursor(egui::CursorIcon::PointingHand)
    } else {
        response
    }
}

pub fn button(ui: &mut egui::Ui, p: &Palette, text: &str, enabled: bool) -> egui::Response {
    button_core(ui, p, text, enabled, false)
}

fn lerp(a: Color32, b: Color32, t: f32) -> Color32 {
    let [ar, ag, ab, aa] = a.to_array();
    let [br, bg, bb, ba] = b.to_array();
    let m = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * t).round() as u8;
    Color32::from_rgba_premultiplied(m(ar, br), m(ag, bg), m(ab, bb), m(aa, ba))
}

pub fn toggle(ui: &mut egui::Ui, p: &Palette, on: &mut bool) -> egui::Response {
    let size = Vec2::new(40.0, 22.0);
    let (rect, mut response) = ui.allocate_exact_size(size, Sense::click());
    if response.clicked() {
        *on = !*on;
        response.mark_changed();
    }
    if ui.is_rect_visible(rect) {
        let t = ui.ctx().animate_bool(response.id, *on);
        let painter = ui.painter();
        let track = lerp(p.panel_hi, p.accent, t);
        painter.rect_filled(rect, CornerRadius::same(11), track);
        painter.rect_stroke(
            rect,
            CornerRadius::same(11),
            Stroke::new(1.0_f32, if response.hovered() { p.accent_hi } else { p.line }),
            StrokeKind::Inside,
        );
        // The same glass as the buttons: a lit strip across the track and a
        // glint on the knob.
        let strip = Rect::from_min_max(rect.min + Vec2::new(9.0, 2.0), Pos2::new(rect.max.x - 9.0, rect.min.y + 7.0));
        painter.rect_filled(strip, CornerRadius::same(3), alpha(Color32::WHITE, 26));
        let x = egui::lerp(rect.left() + 11.0..=rect.right() - 11.0, t);
        let knob = Pos2::new(x, rect.center().y);
        painter.circle_filled(knob, 8.0, if *on { Color32::WHITE } else { p.body });
        painter.circle_filled(knob + Vec2::new(-2.2, -2.4), 2.6, alpha(Color32::WHITE, if *on { 90 } else { 40 }));
        painter.circle_stroke(knob, 8.0, Stroke::new(1.0_f32, alpha(Color32::BLACK, 26)));
        if response.has_focus() {
            painter.rect_stroke(rect.expand(3.0), CornerRadius::same(13), Stroke::new(1.5_f32, p.electric), StrokeKind::Outside);
        }
    }
    response.on_hover_cursor(egui::CursorIcon::PointingHand)
}