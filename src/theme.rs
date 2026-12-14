//! Colours, fonts and the small vector icons used across the UI.
use egui::{emath, epaint::CubicBezierShape, pos2, vec2, Color32, Context, FontData, FontDefinitions, FontFamily, Id, Painter, Pos2, Rect, Stroke, Theme, Vec2, Visuals};
use std::sync::Arc;

#[derive(Clone, Copy)]
pub struct Pal {
    pub bg: Color32,
    pub panel: Color32,
    pub raise: Color32,
    pub canvas: Color32,
    pub ink: Color32,
    pub mute: Color32,
    pub faint: Color32,
    pub line: Color32,
    pub line2: Color32,
    pub hover: Color32,
    pub press: Color32,
    pub acc2: Color32,
    pub acc: Color32,
    pub acc_soft: Color32,
    pub on_acc: Color32,
    pub danger: Color32,
    pub dark: bool,
}

/// White at `a`/255 opacity, blended like CSS (#ffffffXX). egui's `from_white_alpha` treats `a`
/// as linear light, which comes out several times brighter than the same value on the web.
pub const fn white_a(a: u8) -> Color32 {
    Color32::from_rgba_premultiplied(a, a, a, a)
}

const fn hex(c: u32) -> Color32 {
    Color32::from_rgb((c >> 16) as u8, (c >> 8) as u8, c as u8)
}

pub fn pal(ctx: &Context) -> Pal {
    if ctx.style().visuals.dark_mode {
        Pal {
            bg: hex(0x0d0b12),
            panel: hex(0x131019),
            raise: hex(0x1b1724),
            canvas: hex(0x08070c),
            ink: hex(0xece9f3),
            mute: hex(0x948ea3),
            faint: hex(0x5d576b),
            line: white_a(15),
            line2: white_a(26),
            hover: white_a(13),
            press: white_a(23),
            acc2: hex(0x9d82f8),
            acc: hex(0x8b6cf6),
            acc_soft: Color32::from_rgba_unmultiplied(139, 108, 246, 36),
            on_acc: hex(0x0d0b12),
            danger: hex(0xff6b72),
            dark: true,
        }
    } else {
        Pal {
            bg: hex(0xf7f6fa),
            panel: hex(0xffffff),
            raise: hex(0xffffff),
            canvas: hex(0xebe9f0),
            ink: hex(0x15121c),
            mute: hex(0x6c6778),
            faint: hex(0xa6a1b2),
            line: Color32::from_rgba_unmultiplied(26, 15, 51, 18),
            line2: Color32::from_rgba_unmultiplied(26, 15, 51, 32),
            hover: Color32::from_rgba_unmultiplied(59, 29, 138, 13),
            press: Color32::from_rgba_unmultiplied(59, 29, 138, 23),
            acc2: hex(0x3d1a99),
            acc: hex(0x4c22b8),
            acc_soft: Color32::from_rgba_unmultiplied(76, 34, 184, 18),
            on_acc: hex(0xffffff),
            danger: hex(0xd93d45),
            dark: false,
        }
    }
}

pub fn install(ctx: &Context) {
    let mut fonts = FontDefinitions::default();
    fonts.font_data.insert("inter".into(), Arc::new(FontData::from_static(crate::engine::FONT)));
    fonts.font_data.insert("inter-medium".into(), Arc::new(FontData::from_static(include_bytes!("../assets/Inter-Medium.otf"))));
    fonts.families.get_mut(&FontFamily::Proportional).unwrap().insert(0, "inter".into());
    fonts.families.insert(FontFamily::Name("medium".into()), vec!["inter-medium".into(), "inter".into()]);
    fonts.families.insert(FontFamily::Name("mark".into()), vec!["inter".into()]);
    ctx.set_fonts(fonts);
    ctx.options_mut(|o| {
        o.theme_preference = egui::ThemePreference::System;
        o.zoom_with_keyboard = false;
    });
    for theme in [Theme::Dark, Theme::Light] {
        ctx.style_mut_of(theme, |s| {
            s.spacing.button_padding = vec2(10.0, 6.0);
            s.spacing.item_spacing = vec2(6.0, 6.0);
            s.spacing.interact_size.y = 30.0;
            s.interaction.tooltip_delay = 0.45;
            s.interaction.show_tooltips_only_when_still = false;
            s.animation_time = 0.16;
            s.text_styles.insert(egui::TextStyle::Body, egui::FontId::proportional(13.5));
            s.text_styles.insert(egui::TextStyle::Button, egui::FontId::proportional(13.5));
            s.text_styles.insert(egui::TextStyle::Small, egui::FontId::proportional(11.5));
            s.text_styles.insert(egui::TextStyle::Heading, egui::FontId::new(22.0, FontFamily::Name("medium".into())));
        });
    }
    ctx.set_visuals_of(Theme::Dark, visuals(true));
    ctx.set_visuals_of(Theme::Light, visuals(false));
}

fn visuals(dark: bool) -> Visuals {
    let mut v = if dark { Visuals::dark() } else { Visuals::light() };
    let p = if dark {
        (hex(0x131019), hex(0x1b1724), hex(0xece9f3), hex(0x8b6cf6), white_a(22), white_a(14))
    } else {
        (hex(0xffffff), hex(0xffffff), hex(0x15121c), hex(0x4c22b8), Color32::from_rgba_unmultiplied(26, 15, 51, 30), Color32::from_rgba_unmultiplied(59, 29, 138, 16))
    };
    let (panel, raise, ink, acc, line, hover) = p;
    v.panel_fill = panel;
    v.window_fill = raise;
    v.extreme_bg_color = if dark { hex(0x0d0b12) } else { hex(0xf7f6fa) };
    v.faint_bg_color = hover;
    v.window_corner_radius = 14.into();
    v.menu_corner_radius = 10.into();
    v.window_stroke = Stroke::new(1.0, line);
    v.window_shadow = egui::epaint::Shadow { offset: [0, 10], blur: 32, spread: 0, color: Color32::from_black_alpha(if dark { 150 } else { 45 }) };
    v.popup_shadow = egui::epaint::Shadow { offset: [0, 6], blur: 20, spread: 0, color: Color32::from_black_alpha(if dark { 120 } else { 35 }) };
    v.selection.bg_fill = Color32::from_rgba_unmultiplied(acc.r(), acc.g(), acc.b(), 70);
    v.selection.stroke = Stroke::new(1.0, acc);
    v.hyperlink_color = acc;
    v.override_text_color = Some(ink);
    for w in [&mut v.widgets.inactive, &mut v.widgets.hovered, &mut v.widgets.active, &mut v.widgets.open, &mut v.widgets.noninteractive] {
        w.corner_radius = 8.into();
        w.fg_stroke.color = ink;
    }
    v.widgets.noninteractive.bg_stroke = Stroke::new(1.0, line);
    v.widgets.inactive.weak_bg_fill = Color32::TRANSPARENT;
    v.widgets.inactive.bg_fill = hover;
    v.widgets.inactive.bg_stroke = Stroke::NONE;
    v.widgets.hovered.weak_bg_fill = hover;
    v.widgets.hovered.bg_fill = hover;
    v.widgets.hovered.bg_stroke = Stroke::NONE;
    v.widgets.hovered.expansion = 0.0;
    v.widgets.active.weak_bg_fill = hover;
    v.widgets.active.bg_fill = hover;
    v.widgets.active.bg_stroke = Stroke::NONE;
    v.widgets.active.expansion = 0.0;
    v.widgets.open.weak_bg_fill = hover;
    v.text_cursor.stroke = Stroke::new(2.0, acc);
    v
}

#[derive(Clone, Copy, PartialEq)]
pub enum Ic {
    Sidebar,
    Prev,
    Next,
    Minus,
    Plus,
    Search,
    Open,
    Edit,
    Select,
    Text,
    Draw,
    Highlight,
    Redact,
    Undo,
    Redo,
    RotL,
    RotR,
    Dup,
    Trash,
    Close,
    Up,
    Down,
    Settings,
}

/// Draws a 16×16 line icon centred in `r`.
pub fn icon(p: &Painter, r: Rect, ic: Ic, c: Color32) {
    icon_t(p, r, ic, c, 1.0, 0.0);
}

/// Like `icon`, scaled and rotated (radians) about its centre, for hover motion.
pub fn icon_t(p: &Painter, r: Rect, ic: Ic, c: Color32, scale: f32, angle: f32) {
    let ctr = r.center();
    let rot = emath::Rot2::from_angle(angle);
    let q = move |x: f32, y: f32| ctr + rot * (vec2(x - 8.0, y - 8.0) * scale);
    let s = Stroke::new(1.5, c);
    let c_col = c;
    let line = |pts: &[Pos2]| {
        p.add(egui::Shape::line(pts.to_vec(), s));
    };
    let rrect = |a: Pos2, b: Pos2, rad: f32| {
        p.rect_stroke(Rect::from_two_pos(a, b), rad, s, egui::StrokeKind::Middle);
    };
    match ic {
        Ic::Settings => {
            // a gear: ring, hub and eight teeth
            let c = q(8.0, 8.0);
            let r = (q(13.0, 8.0) - c).length();
            p.circle_stroke(c, r, s);
            p.circle_stroke(c, r * 0.42, s);
            for k in 0..8 {
                let a = k as f32 * std::f32::consts::FRAC_PI_4;
                let d = vec2(a.cos(), a.sin());
                p.line_segment([c + d * r, c + d * (r + 1.9 * (q(9.0, 8.0) - q(8.0, 8.0)).length())], Stroke::new(2.0, c_col));
            }
        }
        Ic::Sidebar => {
            rrect(q(1.75, 2.75), q(14.25, 13.25), 2.2);
            line(&[q(6.0, 2.75), q(6.0, 13.25)]);
        }
        Ic::Prev => line(&[q(10.0, 4.0), q(6.0, 8.0), q(10.0, 12.0)]),
        Ic::Next => line(&[q(6.0, 4.0), q(10.0, 8.0), q(6.0, 12.0)]),
        Ic::Up => line(&[q(4.0, 10.0), q(8.0, 6.0), q(12.0, 10.0)]),
        Ic::Down => line(&[q(4.0, 6.0), q(8.0, 10.0), q(12.0, 6.0)]),
        Ic::Minus => line(&[q(3.5, 8.0), q(12.5, 8.0)]),
        Ic::Plus => {
            line(&[q(3.5, 8.0), q(12.5, 8.0)]);
            line(&[q(8.0, 3.5), q(8.0, 12.5)]);
        }
        Ic::Close => {
            line(&[q(4.5, 4.5), q(11.5, 11.5)]);
            line(&[q(11.5, 4.5), q(4.5, 11.5)]);
        }
        Ic::Search => {
            p.circle_stroke(q(7.0, 7.0), 4.25, s);
            line(&[q(10.3, 10.3), q(13.5, 13.5)]);
        }
        Ic::Open => line(&[q(2.0, 4.8), q(2.0, 12.0), q(3.6, 13.5), q(12.4, 13.5), q(14.0, 12.0), q(14.0, 6.6), q(12.4, 5.0), q(8.1, 5.0), q(6.6, 3.0), q(3.6, 3.0), q(2.0, 4.8)]),
        Ic::Edit => line(&[q(10.5, 2.75), q(13.25, 5.5), q(5.75, 13.0), q(3.0, 13.0), q(3.0, 10.25), q(10.5, 2.75)]),
        Ic::Select => {
            p.add(egui::Shape::convex_polygon(vec![q(3.5, 2.5), q(12.0, 7.25), q(8.1, 8.4), q(6.5, 12.0)], Color32::TRANSPARENT, s));
        }
        Ic::Text => {
            line(&[q(3.5, 3.75), q(12.5, 3.75)]);
            line(&[q(8.0, 3.75), q(8.0, 12.75)]);
            line(&[q(6.25, 12.75), q(9.75, 12.75)]);
        }
        Ic::Draw => {
            p.add(CubicBezierShape::from_points_stroke([q(2.5, 11.5), q(5.0, 5.0), q(8.0, 4.0), q(8.5, 8.0)], false, Color32::TRANSPARENT, s));
            p.add(CubicBezierShape::from_points_stroke([q(8.5, 8.0), q(9.0, 12.0), q(12.0, 11.0), q(13.5, 7.5)], false, Color32::TRANSPARENT, s));
        }
        Ic::Highlight => {
            line(&[q(9.75, 2.75), q(13.25, 6.25), q(7.75, 11.75), q(4.25, 11.75), q(4.25, 8.25), q(9.75, 2.75)]);
            line(&[q(2.75, 13.5), q(13.25, 13.5)]);
        }
        Ic::Redact => {
            p.rect_filled(Rect::from_two_pos(q(2.25, 4.25), q(13.75, 11.75)), 1.5, c);
        }
        Ic::Undo => {
            line(&[q(5.5, 4.0), q(2.5, 7.0), q(5.5, 10.0)]);
            p.add(CubicBezierShape::from_points_stroke([q(2.5, 7.0), q(14.5, 7.0), q(14.5, 13.5), q(8.0, 13.5)], false, Color32::TRANSPARENT, s));
        }
        Ic::Redo => {
            line(&[q(10.5, 4.0), q(13.5, 7.0), q(10.5, 10.0)]);
            p.add(CubicBezierShape::from_points_stroke([q(13.5, 7.0), q(1.5, 7.0), q(1.5, 13.5), q(8.0, 13.5)], false, Color32::TRANSPARENT, s));
        }
        Ic::RotL | Ic::RotR => {
            let f = |x: f32, y: f32| if ic == Ic::RotL { q(x, y) } else { q(16.0 - x, y) };
            line(&[f(3.0, 2.5), f(3.0, 6.0), f(6.5, 6.0)]);
            let pts: Vec<Pos2> = (0..=20)
                .map(|i| {
                    let a = (200.0 + i as f32 * 14.0f32).to_radians();
                    let (cx, cy) = (8.5, 8.5);
                    let pt = (cx + 5.25 * a.cos(), cy + 5.25 * a.sin());
                    f(pt.0, pt.1)
                })
                .collect();
            line(&pts);
        }
        Ic::Dup => {
            rrect(q(5.25, 5.25), q(13.5, 13.5), 1.75);
            line(&[q(10.75, 5.25), q(10.75, 3.5), q(9.75, 2.5), q(3.5, 2.5), q(2.5, 3.5), q(2.5, 9.75), q(3.5, 10.75), q(5.25, 10.75)]);
        }
        Ic::Trash => {
            line(&[q(2.75, 4.5), q(13.25, 4.5)]);
            line(&[q(6.25, 4.5), q(6.25, 3.0), q(9.75, 3.0), q(9.75, 4.5)]);
            line(&[q(4.25, 4.5), q(4.9, 13.0), q(11.1, 13.0), q(11.75, 4.5)]);
        }
    }
}

/// The app mark: an even triangle with large dots (logo C).
pub fn logo(p: &Painter, center: Pos2, size: f32, c: Color32) {
    let k = size / 256.0;
    let pt = |x: f32, y: f32| center + vec2((x - 128.0) * k, (y - 128.0) * k);
    let a = pt(128.0, 66.0);
    let b = pt(55.25, 192.0);
    let d = pt(200.75, 192.0);
    p.add(egui::Shape::convex_polygon(vec![a, b, d], Color32::from_rgba_unmultiplied(c.r(), c.g(), c.b(), 40), Stroke::NONE));
    p.add(egui::Shape::closed_line(vec![a, b, d], Stroke::new(15.0 * k, c)));
    for q in [a, b, d] {
        p.circle_filled(q, 26.0 * k, c);
    }
}

pub fn ease(t: f32) -> f32 {
    1.0 - (1.0 - t.clamp(0.0, 1.0)).powi(3)
}

pub fn lerp_c(a: Color32, b: Color32, t: f32) -> Color32 {
    let l = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * t) as u8;
    Color32::from_rgba_unmultiplied(l(a.r(), b.r()), l(a.g(), b.g()), l(a.b(), b.b()), l(a.a(), b.a()))
}

pub fn pt(x: f32, y: f32) -> Pos2 {
    pos2(x, y)
}

/// CSS-style cubic-bezier easing.
pub fn bezier(x1: f32, y1: f32, x2: f32, y2: f32, t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    if t <= 0.0 || t >= 1.0 {
        return t;
    }
    let bx = |s: f32| 3.0 * (1.0 - s) * (1.0 - s) * s * x1 + 3.0 * (1.0 - s) * s * s * x2 + s * s * s;
    let by = |s: f32| 3.0 * (1.0 - s) * (1.0 - s) * s * y1 + 3.0 * (1.0 - s) * s * s * y2 + s * s * s;
    // solve x(s) = t by bisection (monotonic in x)
    let (mut lo, mut hi) = (0.0f32, 1.0f32);
    for _ in 0..24 {
        let mid = (lo + hi) / 2.0;
        if bx(mid) < t {
            lo = mid;
        } else {
            hi = mid;
        }
    }
    by((lo + hi) / 2.0)
}

/// The smooth ease-out used for most motion.
pub fn ease_out(t: f32) -> f32 {
    bezier(0.2, 0.8, 0.2, 1.0, t)
}

/// A soft spring with a little overshoot, for things that pop or slide into place.
pub fn spring(t: f32) -> f32 {
    bezier(0.34, 1.4, 0.5, 1.0, t)
}

#[derive(Clone, Copy)]
struct AnimState {
    from: f32,
    to: f32,
    t0: f64,
}

/// Animates a value towards `target` over `dur` seconds along `curve`, and keeps repainting
/// only while it is moving. Retargeting mid-way starts from the current value.
pub fn anim(ctx: &Context, id: Id, target: f32, dur: f32, curve: fn(f32) -> f32) -> f32 {
    let now = ctx.input(|i| i.time);
    let st = ctx.data_mut(|d| d.get_temp::<AnimState>(id));
    let value_at = |s: AnimState| -> f32 {
        let t = ((now - s.t0) as f32 / dur).clamp(0.0, 1.0);
        s.from + (s.to - s.from) * curve(t)
    };
    let s = match st {
        None => AnimState { from: target, to: target, t0: now - dur as f64 },
        Some(s) if s.to != target => AnimState { from: value_at(s), to: target, t0: now },
        Some(s) => s,
    };
    ctx.data_mut(|d| d.insert_temp(id, s));
    if ((now - s.t0) as f32) < dur {
        ctx.request_repaint();
    }
    value_at(s)
}

/// Like `anim`, but starts from `from` the first time it is called.
pub fn anim_from(ctx: &Context, id: Id, from: f32, target: f32, dur: f32, curve: fn(f32) -> f32) -> f32 {
    if ctx.data(|d| d.get_temp::<AnimState>(id)).is_none() {
        let now = ctx.input(|i| i.time);
        ctx.data_mut(|d| d.insert_temp(id, AnimState { from, to: target, t0: now }));
    }
    anim(ctx, id, target, dur, curve)
}

/// A filled, rotated rounded rectangle (egui can't rotate rect shapes itself).
pub fn rotated_rect(center: Pos2, size: Vec2, radius: f32, angle: f32) -> Vec<Pos2> {
    let (hw, hh) = (size.x / 2.0, size.y / 2.0);
    let r = radius.min(hw).min(hh);
    let mut pts = vec![];
    for (cx, cy, a0) in [(hw - r, -hh + r, -90.0f32), (hw - r, hh - r, 0.0), (-hw + r, hh - r, 90.0), (-hw + r, -hh + r, 180.0)] {
        for k in 0..=5 {
            let a = (a0 + k as f32 * 18.0).to_radians();
            pts.push(vec2(cx + r * a.cos(), cy + r * a.sin()));
        }
    }
    let rot = emath::Rot2::from_angle(angle);
    pts.into_iter().map(|p| center + rot * p).collect()
}

/// Forgets an animation, so the next `anim_from` starts over.
pub fn anim_reset(ctx: &Context, id: Id) {
    ctx.data_mut(|d| d.remove::<AnimState>(id));
}

/// Puts an animation at `value` right now (no motion), so the next change starts from there.
pub fn anim_set(ctx: &Context, id: Id, value: f32) {
    let now = ctx.input(|i| i.time);
    ctx.data_mut(|d| d.insert_temp(id, AnimState { from: value, to: value, t0: now - 10.0 }));
}
