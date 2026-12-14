// UI half of App (included from app.rs so it shares private types).

impl eframe::App for App {
    /// Ctrl+Tab switches tabs; take it out before egui uses Tab to move keyboard focus.
    fn raw_input_hook(&mut self, _ctx: &Context, raw: &mut egui::RawInput) {
        let mut cycle = None;
        raw.events.retain(|e| match e {
            Event::Key { key: Key::Tab, pressed, modifiers, .. } if modifiers.command => {
                if *pressed {
                    cycle = Some(modifiers.shift);
                }
                false
            }
            _ => true,
        });
        if cycle.is_some() {
            self.tab_cycle = cycle;
        }
    }

    fn update(&mut self, ctx: &Context, _frame: &mut eframe::Frame) {
        self.frame += 1;
        self.now = ctx.input(|i| i.time);
        self.window_geometry(ctx);
        self.reap_tabs();
        if ctx.input(|i| i.viewport().close_requested()) && !self.closing_window && self.any_dirty() {
            ctx.send_viewport_cmd(ViewportCommand::CancelClose);
            let n = (0..self.tabs.len()).filter(|&k| self.tabs[k].closing.is_none() && self.tab_dirty(k)).count();
            self.confirm = Some(Confirm {
                title: "Quit Previ?".into(),
                text: if n > 1 { format!("{n} documents have changes that haven't been exported and will be lost.") } else { "You have changes that haven't been exported and will be lost.".into() },
                ok: "Quit without exporting".into(),
                action: Pending::CloseWindow,
            });
        }
        self.finish_delete(ctx);
        if self.page_seen.len() != self.pages.len() {
            let now = self.now;
            for p in &self.pages {
                self.page_seen.entry(p.id).or_insert(now);
                self.seen.entry(p.id).or_insert(now);
            }
        }
        if cfg!(debug_assertions) && std::env::var_os("PREVI_FRAMES").is_some() && self.frame % 30 == 0 {
            eprintln!("frame {} t={:.2}", self.frame, ctx.input(|i| i.time));
        }
        self.pump(ctx);
        let pal = theme::pal(ctx);
        self.drops(ctx);
        if cfg!(debug_assertions) && ctx.input(|i| i.key_pressed(Key::F12)) {
            self.dump_state();
        }
        if self.confirm.is_none() && self.export.is_none() && self.ask_default != AskDefault::Open {
            self.keys(ctx);
        }
        self.top_bar(ctx, &pal);
        self.tab_bar(ctx, &pal);
        self.side_panel(ctx, &pal);
        CentralPanel::default().frame(Frame::NONE.fill(pal.canvas)).show(ctx, |ui| self.viewer(ui, &pal));
        self.edit_toolbar(ctx, &pal);
        self.find_bar(ctx, &pal);
        self.overlays(ctx, &pal);
        self.menu_overlay(ctx, &pal);

        tooltip_overlay(ctx, &pal);
        self.export_dialog(ctx, &pal);
        self.confirm_dialog(ctx, &pal);
        self.default_prompt(ctx, &pal);
        self.renders(ctx);
        let title = if self.pages.is_empty() { "Previ".to_string() } else { format!("{} – Previ", self.name) };
        if title != self.title {
            ctx.send_viewport_cmd(ViewportCommand::Title(title.clone()));
            self.title = title;
        }
    }
}

thread_local! {
    /// (vertical offset, opacity) applied to the buttons being drawn, for the bar's rise-in.
    static RISE: std::cell::Cell<(f32, f32)> = const { std::cell::Cell::new((0.0, 1.0)) };
}
fn set_rise(v: (f32, f32)) {
    RISE.with(|r| r.set(v));
}
fn rise() -> (f32, f32) {
    RISE.with(|r| r.get())
}

#[derive(Clone, Copy, PartialEq)]
enum Btn {
    Plain,
    Ghost,
    Primary,
}

/// Hover / press / icon-pop state shared by all buttons: (hover 0..1, press scale, icon scale).
fn btn_motion(ui: &Ui, resp: &Response, enabled: bool) -> (f32, f32, f32, bool) {
    let ctx = ui.ctx();
    let hov = enabled && resp.hovered();
    let down = enabled && resp.is_pointer_button_down_on();
    let h = theme::anim(ctx, resp.id.with("h"), if hov { 1.0 } else { 0.0 }, 0.15, theme::ease_out);
    // press: a quick dip, then a springy return when you let go
    let press = if down { theme::anim(ctx, resp.id.with("p"), 0.95, 0.08, theme::ease_out) } else { theme::anim(ctx, resp.id.with("p"), 1.0, 0.38, theme::spring) };
    let isc = theme::anim(ctx, resp.id.with("i"), if hov { 1.08 } else { 1.0 }, 0.25, theme::spring);
    (h, press, isc, down)
}

/// An icon button (32×32 by default).
fn ibtn(ui: &mut Ui, pal: &Pal, ic: Ic, tip: &str, enabled: bool, on: bool) -> Response {
    ibtn_sized(ui, pal, ic, tip, enabled, on, 32.0)
}

fn ibtn_sized(ui: &mut Ui, pal: &Pal, ic: Ic, tip: &str, enabled: bool, on: bool, size: f32) -> Response {
    ibtn_sized_w(ui, pal, ic, tip, enabled, on, vec2(size, size))
}

fn ibtn_sized_w(ui: &mut Ui, pal: &Pal, ic: Ic, tip: &str, enabled: bool, on: bool, size: Vec2) -> Response {
    let (r, resp) = ui.allocate_exact_size(size, if enabled { Sense::click() } else { Sense::hover() });
    let (dy, op) = rise();
    let r = r.translate(vec2(0.0, dy));
    let (h, press, isc, down) = btn_motion(ui, &resp, enabled);
    let bg = if on {
        pal.acc_soft
    } else if down {
        pal.press
    } else {
        theme::lerp_c(Color32::TRANSPARENT, pal.hover, h)
    };
    let br = Rect::from_center_size(r.center(), r.size() * press);
    let p = ui.painter();
    p.rect_filled(br, 8.0, bg.gamma_multiply(op));
    let br = Rect::from_center_size(br.center(), vec2(br.height(), br.height()));
    let c = if on { pal.acc } else { pal.ink };
    let c = c.gamma_multiply(op * if enabled { 1.0 } else { 0.35 });
    // the zoom-in plus turns a quarter on hover, rotate icons lean the way they turn
    let ang = match ic {
        Ic::Plus => (isc - 1.0) / 0.08 * std::f32::consts::FRAC_PI_2,
        Ic::RotL => -(isc - 1.0) / 0.08 * 0.7,
        Ic::RotR => (isc - 1.0) / 0.08 * 0.7,
        _ => 0.0,
    };
    theme::icon_t(p, br, ic, c, isc * press, ang);
    resp.tip(tip)
}

/// A text button, optionally with a leading icon.
fn tbtn(ui: &mut Ui, pal: &Pal, ic: Option<Ic>, text: &str, kind: Btn, enabled: bool, ink_on: bool) -> Response {
    let medium = FontId::new(13.0, FontFamily::Name("medium".into()));
    let font = if kind == Btn::Plain { FontId::proportional(13.0) } else { medium };
    let g = ui.painter().layout_no_wrap(text.to_string(), font, Color32::WHITE);
    let pad = match kind {
        Btn::Primary => 14.0,
        Btn::Ghost => 12.0,
        Btn::Plain => 9.0,
    };
    let iw = if ic.is_some() { 22.0 } else { 0.0 };
    let (r, resp) = ui.allocate_exact_size(vec2(g.size().x + pad * 2.0 + iw, 32.0), if enabled { Sense::click() } else { Sense::hover() });
    let (dy, op) = rise();
    let r = r.translate(vec2(0.0, dy));
    let (h, press, isc, down) = btn_motion(ui, &resp, enabled);
    let ink = theme::anim(ui.ctx(), resp.id.with("ink"), if ink_on { 1.0 } else { 0.0 }, 0.2, theme::ease_out);
    let br = Rect::from_center_size(r.center(), r.size() * press);
    let p = ui.painter();
    let dis = if enabled { 1.0 } else { 0.35 };
    let (bg, stroke, fg) = match kind {
        Btn::Primary => {
            if enabled {
                // a soft glow in the accent colour when hovered
                p.add(egui::epaint::Shadow { offset: [0, 4], blur: 14, spread: 0, color: pal.acc.gamma_multiply(0.45 * h * op) }.as_shape(br.shrink(3.0), 8));
            }
            (theme::lerp_c(pal.acc, pal.acc2, h), Stroke::NONE, pal.on_acc)
        }
        Btn::Ghost => {
            let base = if down { pal.press } else { theme::lerp_c(Color32::TRANSPARENT, pal.hover, h) };
            (theme::lerp_c(base, pal.ink, ink), Stroke::new(1.0, theme::lerp_c(theme::lerp_c(pal.faint.gamma_multiply(0.45), pal.faint, h), pal.ink, ink)), theme::lerp_c(pal.ink, pal.bg, ink))
        }
        Btn::Plain => (if down { pal.press } else { theme::lerp_c(Color32::TRANSPARENT, pal.hover, h) }, Stroke::NONE, pal.ink),
    };
    p.rect(br, 8.0, bg.gamma_multiply(op * dis), Stroke::new(stroke.width, stroke.color.gamma_multiply(op * dis)), StrokeKind::Inside);
    if kind == Btn::Primary && enabled {
        // inner top highlight
        p.hline(br.shrink(6.0).x_range(), br.min.y + 1.0, Stroke::new(1.0, theme::white_a((38.0 * op) as u8)));
    }
    let fg = fg.gamma_multiply(op * dis);
    let mut x = br.center().x - (g.size().x + iw) * press / 2.0;
    if let Some(ic) = ic {
        theme::icon_t(p, Rect::from_center_size(pos2(x + 8.0 * press, br.center().y), vec2(16.0, 16.0)), ic, fg, isc * press, 0.0);
        x += iw * press;
    }
    let text_pos = pos2(x, br.center().y - g.size().y * press / 2.0);
    if (press - 1.0).abs() < 0.001 {
        p.galley_with_override_text_color(text_pos, g, fg);
    } else {
        let font = if kind == Btn::Plain { FontId::proportional(13.0 * press) } else { FontId::new(13.0 * press, FontFamily::Name("medium".into())) };
        p.text(text_pos, Align2::LEFT_TOP, text, font, fg);
    }
    resp
}

fn pill_button(ui: &mut Ui, pal: &Pal, text: &str, primary: bool, enabled: bool) -> Response {
    tbtn(ui, pal, None, text, if primary { Btn::Primary } else { Btn::Ghost }, enabled, false)
}

/// Springs a floating layer into place: it slides by `dy` and scales from `s0` around `pivot`
/// as `t` goes 0 → 1 (t may overshoot 1 with the spring curve).
fn spring_layer(ctx: &Context, layer: LayerId, pivot: Pos2, t: f32, dy: f32, s0: f32) {
    let s = s0 + (1.0 - s0) * t;
    let tr = vec2(pivot.x * (1.0 - s), pivot.y * (1.0 - s) + dy * (1.0 - t));
    ctx.set_transform_layer(layer, emath::TSTransform::new(tr, s));
}

/// Fades in a dim backdrop and springs the dialog `id` up into place.
fn dialog_motion(ctx: &Context, id: Id) {
    let t = theme::anim_from(ctx, id.with("open"), 0.0, 1.0, 0.35, theme::spring);
    let fade = theme::anim_from(ctx, id.with("fade"), 0.0, 1.0, 0.2, |x| x);
    let screen = ctx.screen_rect();
    let dark = ctx.style().visuals.dark_mode;
    let alpha = if dark { 128.0 } else { 51.0 };
    ctx.layer_painter(LayerId::new(Order::Middle, Id::new("dialog_backdrop"))).rect_filled(screen, 0.0, Color32::from_black_alpha((alpha * fade) as u8));
    spring_layer(ctx, LayerId::new(Order::Foreground, id), screen.center(), t, 8.0, 0.97);
}

fn dialog_closed(ctx: &Context, id: Id) {
    theme::anim_reset(ctx, id.with("open"));
    theme::anim_reset(ctx, id.with("fade"));
}

/// A row of option chips with one accent highlight that springs to the chosen one (like a
/// segmented control). Returns the index clicked, if any.
fn chip_group(ui: &mut Ui, pal: &Pal, gid: Id, items: &[(String, bool)], selected: usize) -> Option<usize> {
    let ctx = ui.ctx().clone();
    let bg = ui.painter().add(Shape::Noop);
    let mut rects = vec![];
    let mut clicked = None;
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = vec2(6.0, 6.0);
        for (k, (text, enabled)) in items.iter().enumerate() {
            let on = k == selected;
            let font = FontId::new(13.0, FontFamily::Name("medium".into()));
            let g = ui.painter().layout_no_wrap(text.clone(), font, pal.ink);
            let (r, resp) = ui.allocate_exact_size(vec2(g.size().x + 24.0, 32.0), if *enabled { Sense::click() } else { Sense::hover() });
            let (h, press, _, _) = btn_motion(ui, &resp, *enabled);
            let t = theme::anim(&ctx, resp.id.with("on"), if on { 1.0 } else { 0.0 }, 0.2, theme::ease_out);
            let cr = Rect::from_center_size(r.center(), r.size() * press);
            // quiet outline, brighter on hover; the chosen one is outlined by the sliding highlight
            let stroke = theme::lerp_c(pal.faint.gamma_multiply(0.45), pal.faint, h).gamma_multiply(1.0 - t);
            ui.painter().rect_stroke(cr, 9.0, Stroke::new(1.0, stroke), StrokeKind::Inside);
            let fc = if !*enabled { pal.faint.gamma_multiply(0.6) } else { theme::lerp_c(theme::lerp_c(pal.mute, pal.ink, h), pal.acc, t) };
            if (press - 1.0).abs() < 0.001 {
                ui.painter().galley(cr.center() - g.size() / 2.0, g, fc);
            } else {
                ui.painter().text(cr.center(), Align2::CENTER_CENTER, text, FontId::new(13.0 * press, FontFamily::Name("medium".into())), fc);
            }
            if *enabled && resp.clicked() {
                clicked = Some(k);
            }
            rects.push((r, press));
        }
    });
    if let (Some(&(target, press)), Some(&(first, _))) = (rects.get(selected), rects.first()) {
        // animate relative to the group, so the highlight only travels when the choice changes,
        // and moves together with its chips when the dialog grows or shrinks
        let origin = first.min;
        let dx = theme::anim(&ctx, gid.with("x"), target.min.x - origin.x, 0.32, theme::spring);
        let dy = theme::anim(&ctx, gid.with("y"), target.min.y - origin.y, 0.32, theme::spring);
        let w = theme::anim(&ctx, gid.with("w"), target.width(), 0.32, theme::spring);
        let r = Rect::from_min_size(origin + vec2(dx, dy), vec2(w, target.height()));
        let r = Rect::from_center_size(r.center(), r.size() * press);
        ui.painter().set(bg, Shape::Vec(vec![
            Shape::rect_filled(r, 9.0, pal.acc_soft),
            Shape::Rect(egui::epaint::RectShape::stroke(r, 9.0, Stroke::new(1.0, pal.acc), StrokeKind::Inside)),
        ]));
    }
    clicked
}

/// Shows `add` in a strip that eases open (and closed) instead of popping in.
fn reveal<R>(ui: &mut Ui, id: Id, show: bool, height: f32, add: impl FnOnce(&mut Ui) -> R) -> Option<R> {
    let t = theme::anim(ui.ctx(), id, if show { 1.0 } else { 0.0 }, 0.28, theme::ease_out);
    if t <= 0.001 {
        return None;
    }
    let w = ui.available_width();
    let (r, _) = ui.allocate_exact_size(vec2(w, (height * t).round()), Sense::hover());
    let mut child = ui.new_child(UiBuilder::new().max_rect(Rect::from_min_size(r.min + vec2(0.0, -6.0 * (1.0 - t)), vec2(w, height))));
    child.set_clip_rect(r.expand2(vec2(4.0, 0.0)).intersect(ui.clip_rect()));
    child.multiply_opacity(t);
    Some(add(&mut child))
}

/// A keyboard key chip, like the web version's <kbd>.
fn kbd(p: &Painter, pal: &Pal, at: Pos2, key: &str) -> f32 {
    let g = p.layout_no_wrap(key.to_string(), FontId::new(11.0, FontFamily::Name("medium".into())), pal.mute);
    let r = Rect::from_min_size(at - vec2(0.0, 9.5), vec2(g.size().x + 12.0, 19.0));
    p.rect(r, 5.0, pal.panel, Stroke::new(1.0, pal.line2), StrokeKind::Inside);
    p.hline(r.shrink2(vec2(3.0, 0.0)).x_range(), r.max.y - 0.5, Stroke::new(1.0, pal.line2));
    p.galley(r.center() - g.size() / 2.0, g, pal.mute);
    r.width()
}

impl App {

    // ------------------------------------------------------------ top bar

    fn top_bar(&mut self, ctx: &Context, pal: &Pal) {
        let has = !self.pages.is_empty();
        let now = ctx.input(|i| i.time);
        if self.start_t < 0.0 {
            self.start_t = now;
        }
        // buttons rise in on launch, a few at a time (like the web version)
        let start = self.start_t;
        let rise_at = |delay: f64| -> (f32, f32) {
            let t = (((now - start - delay) / 0.5) as f32).clamp(0.0, 1.0);
            let e = theme::ease_out(t);
            (10.0 * (1.0 - e), e)
        };
        if now - start < 0.7 {
            ctx.request_repaint();
        }
        let doc_t = theme::anim(ctx, Id::new("doc_vis"), if has { 1.0 } else { 0.0 }, 0.3, theme::ease_out);
        let brand_t = theme::anim(ctx, Id::new("brand_vis"), if has { 1.0 } else { 0.0 }, 0.4, theme::ease_out);
        TopBottomPanel::top("bar").exact_height(52.0).frame(Frame::NONE.fill(pal.panel).inner_margin(Margin::symmetric(10, 0))).show(ctx, |ui| {
            let full = ui.max_rect();
            ui.painter().hline(full.x_range(), full.max.y - 0.5, Stroke::new(1.0, pal.line));
            ui.horizontal_centered(|ui| {
                ui.spacing_mut().item_spacing.x = 4.0;
                set_rise(rise_at(0.0));
                if ibtn(ui, pal, Ic::Sidebar, "Toggle sidebar (Ctrl B)", true, false).clicked() {
                    self.sidebar = !self.sidebar;
                }
                set_rise((0.0, 1.0));
                if brand_t > 0.0 {
                    ui.add_space(6.0);
                    ui.scope(|ui| {
                        ui.multiply_opacity(brand_t);
                        let dy = 3.0 * (1.0 - brand_t);
                        let name = FontId::new(14.0, FontFamily::Name("medium".into()));
                        let g = ui.painter().layout_no_wrap(self.name.clone(), name, pal.ink);
                        let g2 = ui.painter().layout_no_wrap(format!("{} page{}", self.pages.len(), if self.pages.len() == 1 { "" } else { "s" }), FontId::proportional(13.0), pal.faint);
                        let w = g.size().x.min(260.0);
                        let (r, _) = ui.allocate_exact_size(vec2(w + 10.0 + g2.size().x, 32.0), Sense::hover());
                        let base_y = r.center().y + dy;
                        let p = ui.painter().with_clip_rect(Rect::from_min_size(r.min, vec2(w, 32.0)).expand2(vec2(0.0, 4.0)));
                        p.galley(pos2(r.min.x, base_y - g.size().y / 2.0), g, pal.ink);
                        ui.painter().galley(pos2(r.min.x + w + 10.0, base_y - g2.size().y / 2.0 + 0.5), g2, pal.faint);
                    });
                }
            });
            // page navigation, centred in the window
            if doc_t > 0.0 {
                let nav = Rect::from_center_size(full.center(), vec2(176.0, 32.0));
                if nav.min.x > 300.0 {
                    let (dy, op) = rise_at(0.0);
                    ui.scope_builder(UiBuilder::new().max_rect(nav.translate(vec2(0.0, dy))).layout(Layout::left_to_right(Align::Center)), |ui| {
                        ui.multiply_opacity(op * doc_t);
                        Frame::NONE.fill(pal.bg).stroke(Stroke::new(1.0, pal.line)).corner_radius(10).inner_margin(Margin::same(1)).show(ui, |ui| {
                            ui.spacing_mut().item_spacing.x = 2.0;
                            if ibtn_sized(ui, pal, Ic::Prev, "Previous page", self.cur > 0, false, 28.0).clicked() {
                                let c = self.cur.saturating_sub(1);
                                self.goto(ctx, c);
                            }
                            let pid = Id::new("page_input");
                            let r = ui.add(TextEdit::singleline(&mut self.page_input).id(pid).desired_width(40.0).horizontal_align(Align::Center).frame(false).font(FontId::proportional(13.0)).margin(Margin::symmetric(2, 5)));
                            if self.focus_page_input {
                                self.focus_page_input = false;
                                r.request_focus();
                            }
                            // clicking (or Ctrl+G) selects the whole number, so you just type the new one
                            if r.gained_focus() || r.has_focus() && self.select_page_input {
                                self.select_page_input = false;
                                if let Some(mut st) = TextEdit::load_state(ctx, pid) {
                                    let n = self.page_input.chars().count();
                                    st.cursor.set_char_range(Some(egui::text::CCursorRange::two(egui::text::CCursor::new(0), egui::text::CCursor::new(n))));
                                    st.store(ctx, pid);
                                }
                                // a click places the caret after this frame; select again next frame
                                if r.gained_focus() {
                                    self.select_page_input = true;
                                    ctx.request_repaint();
                                }
                            }
                            if r.has_focus() && ui.input(|i| i.key_pressed(Key::Escape)) {
                                self.page_input = (self.cur + 1).to_string();
                                r.surrender_focus();
                            }
                            if r.hovered() && !r.has_focus() {
                                ui.painter().rect_filled(r.rect, 7.0, pal.hover);
                            }
                            if r.has_focus() {
                                ui.painter().rect_stroke(r.rect, 7.0, Stroke::new(1.0, pal.acc), StrokeKind::Inside);
                            }
                            if r.lost_focus() {
                                if ui.input(|i| i.key_pressed(Key::Enter)) {
                                    if let Ok(n) = self.page_input.trim().parse::<usize>() {
                                        self.goto(ctx, n.saturating_sub(1));
                                    }
                                }
                                self.page_input = (self.cur + 1).to_string();
                            }
                            ui.label(RichText::new(format!("of {}", self.pages.len())).color(pal.mute).size(13.0));
                            ui.add_space(2.0);
                            if ibtn_sized(ui, pal, Ic::Next, "Next page", self.cur + 1 < self.pages.len(), false, 28.0).clicked() {
                                self.goto(ctx, self.cur + 1);
                            }
                        });
                    });
                }
            }
            ui.scope_builder(UiBuilder::new().max_rect(full).layout(Layout::right_to_left(Align::Center)), |ui| {
                ui.spacing_mut().item_spacing.x = 4.0;
                set_rise(rise_at(0.1));
                if tbtn(ui, pal, None, "Export", Btn::Primary, has, false).tip("Export (Ctrl E)").clicked() {
                    self.open_export();
                }
                set_rise(rise_at(0.05));
                let er = tbtn(ui, pal, Some(Ic::Edit), "Edit", Btn::Ghost, has, self.edit).tip("Edit mode (E)");
                if er.clicked() {
                    let e = !self.edit;
                    self.set_edit(ctx, e);
                }
                if tbtn(ui, pal, Some(Ic::Open), "Open", Btn::Plain, true, false).tip("Open (Ctrl O)").clicked() {
                    self.open_dialog(None);
                }

                if doc_t > 0.0 {
                    let (dy, op) = rise_at(0.05);
                    set_rise((dy, op * doc_t));
                    if ibtn(ui, pal, Ic::Search, "Find (Ctrl F)", true, self.find.open).clicked() {
                        if self.find.open {
                            self.find.open = false;
                        } else {
                            self.open_find();
                        }
                    }
                    ui.add_space(4.0);
                    ui.allocate_ui_with_layout(vec2(112.0, 32.0), Layout::right_to_left(Align::Center), |ui| {
                        ui.multiply_opacity(op * doc_t);
                        set_rise((dy, 1.0));
                        Frame::NONE.fill(pal.bg).stroke(Stroke::new(1.0, pal.line)).corner_radius(10).inner_margin(Margin::same(1)).show(ui, |ui| {
                            ui.spacing_mut().item_spacing.x = 0.0;
                            if ibtn_sized(ui, pal, Ic::Plus, "Zoom in (Ctrl +)", true, false, 28.0).clicked() {
                                self.fit = None;
                                self.zoom_to(ctx, self.pending_zoom() * 1.25, None, 0.22);
                            }
                            let pct = format!("{:.0}%", self.pending_zoom() * 100.0);
                            let (r, resp) = ui.allocate_exact_size(vec2(52.0, 28.0), Sense::click());
                            let h = theme::anim(ctx, resp.id.with("h"), if resp.hovered() { 1.0 } else { 0.0 }, 0.15, theme::ease_out);
                            ui.painter().rect_filled(r, 8.0, theme::lerp_c(Color32::TRANSPARENT, pal.hover, h));
                            ui.painter().text(r.center(), Align2::CENTER_CENTER, pct, FontId::proportional(12.5), pal.mute);
                            if resp.tip("Fit page / fit width (Ctrl 0)").clicked() {
                                let f = if self.fit == Some(Fit::Page) { Fit::Width } else { Fit::Page };
                                self.do_fit(ctx, f, true);
                            }
                            if ibtn_sized(ui, pal, Ic::Minus, "Zoom out (Ctrl −)", true, false, 28.0).clicked() {
                                self.fit = None;
                                self.zoom_to(ctx, self.pending_zoom() / 1.25, None, 0.22);
                            }
                        });
                    });
                }
                set_rise((0.0, 1.0));
            });
        });
    }

    // ------------------------------------------------------------ tabs

    fn tab_bar(&mut self, ctx: &Context, pal: &Pal) {
        let live = self.tabs.iter().filter(|t| t.closing.is_none()).count();
        let show = theme::anim(ctx, Id::new("tabs_h"), if live >= 2 { 1.0 } else { 0.0 }, 0.32, theme::ease_out);
        if show <= 0.001 {
            return;
        }
        let now = ctx.input(|i| i.time);
        let h = (40.0 * show).round().max(1.0);
        // the strip shares the top bar's colour so both read as one header
        TopBottomPanel::top("tabs").exact_height(h).show_separator_line(false).frame(Frame::NONE.fill(pal.panel)).show(ctx, |ui| {
            let full = ui.max_rect();
            ui.set_clip_rect(full);
            ui.painter().hline(full.x_range(), full.max.y - 0.5, Stroke::new(1.0, pal.line));
            ui.multiply_opacity(show);
            let strip = Rect::from_min_max(pos2(full.min.x + 10.0, full.max.y - 37.0 + 4.0 * (1.0 - show)), pos2(full.max.x - 10.0, full.max.y - 7.0 + 4.0 * (1.0 - show)));
            let n = self.tabs.iter().filter(|t| t.closing.is_none()).count().max(1) as f32;
            let base_w = ((strip.width() - 40.0) / n - 2.0).clamp(110.0, 230.0);
            // target slots: widths grow in on open and shrink away on close
            let mut x = strip.min.x;
            let mut slots = vec![];
            for t in &self.tabs {
                let appear = theme::ease_out(((now - t.opened) / 0.32) as f32);
                let gone = t.closing.map(|c| theme::ease_out(((now - c) / 0.24) as f32)).unwrap_or(0.0);
                let k = appear * (1.0 - gone);
                if appear < 1.0 || t.closing.is_some() {
                    ctx.request_repaint();
                }
                slots.push((t.id, x, base_w * k, k));
                x += (base_w + 2.0) * k;
            }
            let drag_id = self.tab_drag.map(|d| d.0);
            let ptr = ctx.input(|i| i.pointer.latest_pos());
            // where each tab is drawn: it glides to its slot; the one you're holding sits exactly
            // under the pointer (and its glide is kept in step, so letting go eases it home)
            let mut rects: Vec<Rect> = vec![];
            for &(id, tx, w, _) in &slots {
                let held = drag_id == Some(id) && !self.tab_out;
                let r = match (held, self.tab_drag, ptr) {
                    (true, Some((_, off)), Some(p)) => {
                        let x = (p.x - off).clamp(strip.min.x - 8.0, strip.max.x - w + 8.0);
                        theme::anim_set(ctx, Id::new(("tab_x", id)), x);
                        Rect::from_min_size(pos2(x, strip.min.y), vec2(w.max(0.0), strip.height()))
                    }
                    _ => {
                        let gx = theme::anim(ctx, Id::new(("tab_x", id)), tx, 0.26, theme::ease_out);
                        Rect::from_min_size(pos2(gx, strip.min.y), vec2(w.max(0.0), strip.height()))
                    }
                };
                rects.push(r);
            }
            let held_k = drag_id.and_then(|d| self.tab_index(d)).filter(|_| !self.tab_out);
            // the active tab's raised pill slides between tabs with a spring (when you're holding
            // the active tab, the pill travels with it)
            if let Some(ar) = rects.get(self.active).copied().filter(|r| r.width() > 1.0) {
                let (ix, iw) = if held_k == Some(self.active) {
                    theme::anim_set(ctx, Id::new("tab_ind_x"), ar.min.x);
                    theme::anim_set(ctx, Id::new("tab_ind_w"), ar.width());
                    (ar.min.x, ar.width())
                } else {
                    (theme::anim(ctx, Id::new("tab_ind_x"), ar.min.x, 0.34, theme::spring), theme::anim(ctx, Id::new("tab_ind_w"), ar.width(), 0.34, theme::spring))
                };
                if held_k != Some(self.active) {
                    let ir = Rect::from_min_size(pos2(ix, ar.min.y), vec2(iw, ar.height()));
                    let p = ui.painter();
                    p.add(egui::epaint::Shadow { offset: [0, 1], blur: 5, spread: 0, color: Color32::from_black_alpha(if pal.dark { 70 } else { 22 }) }.as_shape(ir, 8));
                    p.rect(ir, 8.0, pal.raise, Stroke::new(1.0, pal.line2), StrokeKind::Inside);
                }
            }
            let mut clicked = None;
            let mut close = None;
            let mut menu = None;
            let hovered_k = ptr.filter(|_| drag_id.is_none()).and_then(|p| rects.iter().position(|r| r.contains(p)));
            // the tab you're holding is drawn last, on its own layer above the others
            let held_layer = ui.painter().clone().with_layer_id(LayerId::new(Order::Foreground, Id::new("tab_held"))).with_clip_rect(full);
            for (k, &(id, _, w, vis)) in slots.iter().enumerate() {
                if w < 2.0 {
                    continue;
                }
                let r = rects[k];
                let resp = ui.interact(r, Id::new(("tab", id)), Sense::click_and_drag());
                let active = k == self.active;
                let held = held_k == Some(k);
                let at = theme::anim(ctx, Id::new(("tab_a", id)), if active { 1.0 } else { 0.0 }, 0.22, theme::ease_out);
                let hv = theme::anim(ctx, Id::new(("tab_h", id)), if hovered_k == Some(k) && !active { 1.0 } else { 0.0 }, 0.15, theme::ease_out);
                let lift = theme::anim(ctx, Id::new(("tab_lift", id)), if held { 1.0 } else { 0.0 }, 0.18, theme::ease_out);
                let faded = drag_id == Some(id) && self.tab_out;
                let mut p = if held || lift > 0.01 { held_layer.clone() } else { ui.painter().clone() };
                p.multiply_opacity(vis * if faded { 0.3 } else { 1.0 });
                if lift > 0.01 {
                    // picked up: raised card with a deeper shadow, a touch above the strip
                    let lr = r.translate(vec2(0.0, -1.0 * lift));
                    p.add(egui::epaint::Shadow { offset: [0, (2.0 + 6.0 * lift) as i8], blur: (6.0 + 14.0 * lift) as u8, spread: 0, color: Color32::from_black_alpha((if pal.dark { 110.0 } else { 40.0 } * lift) as u8) }.as_shape(lr, 8));
                    p.rect(lr, 8.0, theme::lerp_c(pal.panel, pal.raise, lift), Stroke::new(1.0, pal.line2.gamma_multiply(lift)), StrokeKind::Inside);
                } else if hv > 0.01 {
                    p.rect_filled(r.shrink(1.0), 8.0, pal.hover.gamma_multiply(hv));
                }
                // thin dividers between quiet neighbours
                if k + 1 < slots.len() && drag_id.is_none() {
                    let quiet = k != self.active && k + 1 != self.active && hovered_k != Some(k) && hovered_k != Some(k + 1);
                    let dv = theme::anim(ctx, Id::new(("tab_div", id)), if quiet { 1.0 } else { 0.0 }, 0.15, theme::ease_out);
                    if dv > 0.01 {
                        ui.painter().vline(r.max.x + 1.0, Rect::from_center_size(r.center(), vec2(1.0, 14.0)).y_range(), Stroke::new(1.0, pal.line2.gamma_multiply(dv * vis)));
                    }
                }
                let r = r.translate(vec2(0.0, -1.0 * lift));
                let dy = 4.0 * (1.0 - vis);
                let fc = theme::lerp_c(pal.mute, pal.ink, at.max(hv * 0.7).max(lift));
                // page glyph
                let gr = Rect::from_center_size(pos2(r.min.x + 17.0, r.center().y + dy), vec2(10.0, 13.0));
                let gc = theme::lerp_c(pal.faint, pal.acc, at.max(lift));
                let fold = 3.5;
                p.add(Shape::line(vec![gr.left_top(), pos2(gr.max.x - fold, gr.min.y), pos2(gr.max.x, gr.min.y + fold), gr.right_bottom(), gr.left_bottom(), gr.left_top()], Stroke::new(1.3, gc)));
                // name, fading out at the edge when it's too long
                let font = if active { FontId::new(12.5, FontFamily::Name("medium".into())) } else { FontId::proportional(12.5) };
                let text_r = Rect::from_min_max(pos2(r.min.x + 29.0, r.min.y), pos2(r.max.x - 28.0, r.max.y));
                let g = p.layout_no_wrap(self.tab_name(k), font, fc);
                let tp = p.with_clip_rect(text_r.intersect(p.clip_rect()));
                tp.galley(pos2(text_r.min.x, r.center().y - g.size().y / 2.0 + dy), g.clone(), fc);
                if g.size().x > text_r.width() {
                    let bgc = if active || lift > 0.5 { pal.raise } else { theme::lerp_c(pal.panel, pal.hover, hv) };
                    let fade = Rect::from_min_max(pos2(text_r.max.x - 22.0, r.min.y + 2.0), pos2(text_r.max.x, r.max.y - 2.0));
                    let mut mesh = egui::epaint::Mesh::default();
                    mesh.colored_vertex(fade.left_top(), Color32::TRANSPARENT);
                    mesh.colored_vertex(fade.right_top(), bgc);
                    mesh.colored_vertex(fade.right_bottom(), bgc);
                    mesh.colored_vertex(fade.left_bottom(), Color32::TRANSPARENT);
                    mesh.add_triangle(0, 1, 2);
                    mesh.add_triangle(0, 2, 3);
                    p.add(mesh);
                }
                // close button, or the dot for unexported changes until you hover
                let cr = Rect::from_center_size(pos2(r.max.x - 15.0, r.center().y + dy), vec2(20.0, 20.0));
                let cresp = ui.interact(cr, Id::new(("tab_x_btn", id)), Sense::click());
                let ch = theme::anim(ctx, Id::new(("tab_xh", id)), if cresp.hovered() { 1.0 } else { 0.0 }, 0.12, theme::ease_out);
                let dirty = self.tab_dirty(k);
                let show_x = theme::anim(ctx, Id::new(("tab_xs", id)), if (hovered_k == Some(k) || cresp.hovered() || (active && !dirty)) && drag_id.is_none() || held { 1.0 } else { 0.0 }, 0.15, theme::ease_out);
                if dirty && show_x < 0.99 {
                    p.circle_filled(cr.center(), 3.5 * (1.0 - show_x * 0.5), pal.acc.gamma_multiply(1.0 - show_x));
                }
                if show_x > 0.01 {
                    p.circle_filled(cr.center(), 9.0, theme::lerp_c(Color32::TRANSPARENT, pal.press, ch).gamma_multiply(show_x));
                    theme::icon_t(&p, cr, Ic::Close, fc.gamma_multiply(show_x), 0.7 + 0.05 * ch, 0.0);
                }
                if cresp.clicked() {
                    close = Some(k);
                } else if resp.clicked() {
                    clicked = Some(k);
                }
                if resp.middle_clicked() {
                    close = Some(k);
                }
                if resp.secondary_clicked() {
                    menu = Some((k, resp.interact_pointer_pos().unwrap_or(r.center_bottom())));
                }
                if resp.drag_started() && self.tabs[k].closing.is_none() && drag_id.is_none() {
                    if let Some(pp) = resp.interact_pointer_pos() {
                        self.tab_drag = Some((id, pp.x - r.min.x));
                        // picking a tab up also selects it, like a browser
                        if k != self.active {
                            clicked = Some(k);
                        }
                    }
                }
            }
            let x = slots.last().map(|s| theme::anim(ctx, Id::new("tab_plus_x"), s.1 + s.2 + 4.0, 0.26, theme::ease_out)).unwrap_or(strip.min.x);
            // dragging: reorder inside the strip, or pull the tab out to give it its own window
            if let Some((did, _)) = self.tab_drag {
                let ptr = ctx.input(|i| i.pointer.latest_pos());
                if let Some(p) = ptr {
                    self.tab_drag_pos = p;
                }
                let p = self.tab_drag_pos;
                let out = ptr.is_none() || p.y > strip.max.y + 44.0 || p.y < full.min.y - 24.0 || !ctx.screen_rect().contains(p);
                self.tab_out = out;
                if !out {
                    // swap with a neighbour once the held tab's middle passes the neighbour's
                    // middle (with a little slack so it doesn't flicker back and forth)
                    if let Some(from) = self.tab_index(did) {
                        let held_mid = rects[from].center().x;
                        let mut to = from;
                        if from + 1 < slots.len() && self.tabs[from + 1].closing.is_none() && held_mid > slots[from + 1].1 + slots[from + 1].2 * 0.5 - slots[from].2 * 0.5 + 6.0 {
                            to = from + 1;
                        } else if from > 0 && self.tabs[from - 1].closing.is_none() && held_mid < slots[from - 1].1 + slots[from - 1].2 * 0.5 + slots[from].2 * 0.5 - 6.0 {
                            to = from - 1;
                        }
                        if to != from {
                            self.tabs.swap(from, to);
                            if self.active == from {
                                self.active = to;
                            } else if self.active == to {
                                self.active = from;
                            }
                        }
                    }
                } else if let Some(k) = self.tab_index(did) {
                    self.tab_ghost(ctx, pal, k, p);
                }
                ctx.set_cursor_icon(if out { CursorIcon::Move } else { CursorIcon::Grabbing });
                ctx.request_repaint();
                // released (inside or outside the window)
                if !ctx.input(|i| i.pointer.primary_down()) {
                    self.tab_drag = None;
                    if out {
                        self.tab_to_window(ctx, did, p);
                    }
                    self.tab_out = false;
                }
            }
            // new tab
            let pr = Rect::from_min_size(pos2(x, strip.min.y), vec2(30.0, strip.height()));
            let clicked_plus = ui.scope_builder(UiBuilder::new().max_rect(pr), |ui| ibtn_sized_w(ui, pal, Ic::Plus, "Open in a new tab (Ctrl T)", true, false, vec2(30.0, strip.height())).clicked()).inner;
            if clicked_plus {
                self.open_new_tab_dialog();
            }
            if let Some(k) = clicked {
                self.switch_tab(k);
            }
            if let Some(k) = close {
                self.request_close_tab(ctx, k);
            }
            if let Some((k, at)) = menu {
                let id = self.tabs[k].id;
                let has_file = (if k == self.active { &self.paths } else { &self.tabs[k].doc.paths }).first().is_some();
                let items = vec![
                    item("Close tab", "Ctrl W", Act::CloseTab(id)),
                    MenuItem { disabled: live < 2, ..item("Close other tabs", "", Act::CloseOthers(id)) },
                    sep(),
                    MenuItem { disabled: !has_file || self.tab_dirty(k), ..item("Move to new window", "", Act::TabToWindow(id)) },
                ];
                self.menu = Some(Menu { at, items, t0: now });
            }
        });
    }

    /// While a tab is dragged out, a small borderless preview window follows the pointer across
    /// the whole screen; the new Previ window opens where you let go.
    fn tab_ghost(&self, ctx: &Context, pal: &Pal, k: usize, p: Pos2) {
        let blocked = self.tab_dirty(k);
        let has_file = (if k == self.active { &self.paths } else { &self.tabs[k].doc.paths }).first().is_some();
        let origin = ctx.input(|i| i.viewport().inner_rect).map(|r| r.min).unwrap_or(Pos2::ZERO);
        let size = vec2(240.0, 168.0);
        let at = origin + p.to_vec2() - vec2(size.x * 0.5, 18.0);
        let name = self.tab_name(k);
        let note = if !has_file {
            "Nothing to open in a new window"
        } else if blocked {
            "Export your changes first"
        } else {
            "Release to open here"
        };
        let ok = has_file && !blocked;
        let pal = *pal;
        let vb = ViewportBuilder::default()
            .with_title("Previ")
            .with_decorations(false)
            .with_resizable(false)
            .with_taskbar(false)
            .with_always_on_top()
            .with_mouse_passthrough(true)
            .with_position(at)
            .with_inner_size(size);
        ctx.show_viewport_immediate(ViewportId::from_hash_of("previ_tab_ghost"), vb, move |gctx, _class| {
            gctx.send_viewport_cmd(ViewportCommand::OuterPosition(at));
            CentralPanel::default().frame(Frame::NONE.fill(pal.canvas)).show(gctx, |ui| {
                let r = ui.max_rect();
                let p = ui.painter();
                p.rect_stroke(r, 0.0, Stroke::new(1.5, if ok { pal.acc } else { pal.line2 }), StrokeKind::Inside);
                // a miniature Previ window: title bar with the logo and the file's name, a page
                let bar = Rect::from_min_size(r.min + vec2(1.5, 1.5), vec2(r.width() - 3.0, 26.0));
                p.rect_filled(bar, 0.0, pal.panel);
                p.hline(bar.x_range(), bar.max.y, Stroke::new(1.0, pal.line));
                theme::logo(p, pos2(bar.min.x + 15.0, bar.center().y), 15.0, pal.acc);
                let tr = Rect::from_min_max(pos2(bar.min.x + 28.0, bar.min.y), pos2(bar.max.x - 8.0, bar.max.y));
                p.with_clip_rect(tr).text(pos2(tr.min.x, tr.center().y), Align2::LEFT_CENTER, &name, FontId::new(12.0, FontFamily::Name("medium".into())), pal.ink);
                let page = Rect::from_center_size(pos2(r.center().x, bar.max.y + 52.0), vec2(56.0, 72.0));
                p.rect_filled(page.translate(vec2(0.0, 2.0)), 2.0, Color32::from_black_alpha(60));
                p.rect_filled(page, 2.0, Color32::WHITE);
                for (i, w) in [0.45f32, 0.8, 0.7, 0.8, 0.55].iter().enumerate() {
                    let y = page.min.y + 10.0 + i as f32 * 9.0;
                    p.line_segment([pos2(page.min.x + 8.0, y), pos2(page.min.x + 8.0 + (page.width() - 16.0) * w, y)], Stroke::new(2.0, if i == 0 { pal.acc } else { Color32::from_gray(214) }));
                }
                p.text(pos2(r.center().x, r.max.y - 16.0), Align2::CENTER_CENTER, note, FontId::new(12.0, FontFamily::Name("medium".into())), if ok { pal.acc } else { pal.mute });
            });
        });
    }

    /// Opens a dragged-out tab's PDF in a new window where it was dropped, and closes the tab.
    fn tab_to_window(&mut self, ctx: &Context, id: u64, drop: Pos2) {
        theme::anim_reset(ctx, Id::new("tab_ghost"));
        let Some(k) = self.tab_index(id) else { return };
        let path = (if k == self.active { &self.paths } else { &self.tabs[k].doc.paths }).first().cloned();
        let Some(path) = path else { return };
        if self.tab_dirty(k) {
            self.toast(ctx, "Export your changes first, then drag the tab out");
            return;
        }
        // the new window's top-left lands where the preview window's was
        let origin = ctx.input(|i| i.viewport().inner_rect).map(|r| r.min).unwrap_or(Pos2::ZERO);
        let at = origin + drop.to_vec2() - vec2(120.0, 18.0);
        if let Ok(exe) = std::env::current_exe() {
            let _ = std::process::Command::new(exe).arg("--new-window").arg("--at").arg(format!("{:.0},{:.0}", at.x.max(0.0), at.y.max(0.0))).arg(&path).spawn();
            self.close_tab(ctx, k);
        }
    }

    /// First launch: size the window to the screen. Afterwards: remember where it is.
    fn window_geometry(&mut self, ctx: &Context) {
        let (outer, inner, maximized, monitor) = ctx.input(|i| {
            let v = i.viewport();
            (v.outer_rect, v.inner_rect, v.maximized.unwrap_or(false), v.monitor_size)
        });
        if !self.geom_init {
            if let Some(m) = monitor {
                self.geom_init = true;
                // a window opened by dropping a tab keeps fully on screen
                if let (true, Some(o)) = (std::env::args().any(|a| a == "--at"), outer) {
                    let x = o.min.x.min(m.x - o.width()).max(0.0);
                    let y = o.min.y.min(m.y - o.height() - 40.0).max(0.0);
                    if (x - o.min.x).abs() > 1.0 || (y - o.min.y).abs() > 1.0 {
                        ctx.send_viewport_cmd(ViewportCommand::OuterPosition(pos2(x, y)));
                    }
                }
                if crate::shell::setting("window").is_none() && !std::env::args().any(|a| a == "--at") {
                    let w = (m.x * 0.82).clamp(1200.0_f32.min(m.x - 40.0), 1680.0);
                    let h = (m.y * 0.82).clamp(820.0_f32.min(m.y - 60.0), 1120.0);
                    ctx.send_viewport_cmd(ViewportCommand::InnerSize(vec2(w, h)));
                    ctx.send_viewport_cmd(ViewportCommand::OuterPosition(pos2(((m.x - w) / 2.0).max(0.0), ((m.y - h) / 2.0 - 10.0).max(0.0))));
                }
            }
        }
        let (Some(o), Some(i)) = (outer, inner) else { return };
        let geo = if maximized {
            // keep the normal size, just note that it's maximised
            self.geom_saved.map(|g| [g[0], g[1], g[2], g[3], 1.0]).unwrap_or([o.min.x, o.min.y, i.width(), i.height(), 1.0])
        } else {
            [o.min.x.round(), o.min.y.round(), i.width().round(), i.height().round(), 0.0]
        };
        if self.geom_saved != Some(geo) {
            self.geom_saved = Some(geo);
            self.geom_dirty_t = self.now;
            // write once things have settled
            ctx.request_repaint_after(std::time::Duration::from_millis(700));
        } else if self.geom_dirty_t > 0.0 && self.now - self.geom_dirty_t > 0.6 {
            self.geom_dirty_t = 0.0;
            crate::shell::set_setting("window", &geo.iter().map(|v| format!("{v:.0}")).collect::<Vec<_>>().join(","));
        }
    }

    /// Ctrl+T / the + button: pick PDFs to open in new tabs.
    fn open_new_tab_dialog(&mut self) {
        if let Some(files) = rfd::FileDialog::new().add_filter("PDF", &["pdf", "PDF"]).set_title("Open PDF").pick_files() {
            self.open_docs(files);
        }
    }

    // ------------------------------------------------------------ sidebar

    fn side_panel(&mut self, ctx: &Context, pal: &Pal) {
        // width and fade follow the web version: .28s ease, collapsing to nothing
        let t = theme::anim(ctx, Id::new("side_w"), if self.sidebar { 1.0 } else { 0.0 }, 0.28, theme::ease_out);
        if t <= 0.001 {
            return;
        }
        let w = (196.0 * t).round().max(1.0);
        SidePanel::left("side").exact_width(w).resizable(false).show_separator_line(false).frame(Frame::NONE.fill(pal.panel)).show(ctx, |ui| {
            let full = ui.max_rect();
            ui.painter().vline(full.max.x - 0.5, full.y_range(), Stroke::new(1.0, pal.line.gamma_multiply(t)));
            // the panel takes exactly the animated width; its contents are laid out at full width
            // in their own area and simply clipped, so they can't force the panel wider
            ui.expand_to_include_rect(full);
            let mut inner = ui.new_child(UiBuilder::new().max_rect(Rect::from_min_size(full.min, vec2(196.0, full.height()))));
            let ui = &mut inner;
            ui.multiply_opacity(t);
            ui.set_clip_rect(full);
            // header: "Pages" and the count
            let (hr, _) = ui.allocate_exact_size(vec2(196.0, 34.0), Sense::hover());
            let hy = hr.min.y + 14.0 + 7.0;
            ui.painter().text(pos2(hr.min.x + 16.0, hy), Align2::LEFT_CENTER, "Pages", FontId::new(11.5, FontFamily::Name("medium".into())), pal.mute);
            if !self.pages.is_empty() {
                ui.painter().text(pos2(hr.min.x + 196.0 - 16.0, hy), Align2::RIGHT_CENTER, self.pages.len().to_string(), FontId::new(11.5, FontFamily::Name("medium".into())), pal.faint);
            }
            // page actions slide up from the bottom in edit mode
            let a = theme::anim(ctx, Id::new("side_acts"), if self.edit && !self.pages.is_empty() { 1.0 } else { 0.0 }, 0.3, theme::ease_out);
            if a > 0.001 {
                let h = (90.0 * a).round();
                TopBottomPanel::bottom("side_acts").exact_height(h).show_separator_line(false).frame(Frame::NONE).show_inside(ui, |ui| {
                    let r = ui.max_rect();
                    ui.painter().hline(r.x_range(), r.min.y + 0.5, Stroke::new(1.0, pal.line.gamma_multiply(a)));
                    ui.set_clip_rect(r);
                    ui.multiply_opacity(a);
                    let dy = 8.0 * (1.0 - a);
                    let inner = Rect::from_min_size(pos2(r.min.x + 8.0, r.min.y + 8.0 + dy), vec2(196.0 - 16.0, 74.0));
                    let n = self.sel.len();
                    let info = if n > 0 { format!("{n} page{} selected", if n > 1 { "s" } else { "" }) } else { format!("Page {}", self.cur + 1) };
                    ui.painter().text(pos2(inner.center().x, inner.min.y + 10.0), Align2::CENTER_CENTER, info, FontId::proportional(11.0), pal.mute);
                    let bw = (inner.width() - 6.0) / 4.0;
                    let acts = [(Ic::RotL, "Rotate left ([)"), (Ic::RotR, "Rotate right (])"), (Ic::Dup, "Duplicate (Ctrl D)"), (Ic::Trash, "Delete (Del)")];
                    for (k, (ic, tip)) in acts.iter().enumerate() {
                        let br = Rect::from_min_size(pos2(inner.min.x + k as f32 * (bw + 2.0), inner.min.y + 24.0), vec2(bw, 32.0));
                        let clicked = ui.scope_builder(UiBuilder::new().max_rect(br), |ui| ibtn_sized_w(ui, pal, *ic, tip, true, false, vec2(bw, 32.0)).clicked()).inner;
                        if clicked {
                            match k {
                                0 => self.rotate(270),
                                1 => self.rotate(90),
                                2 => self.duplicate_pages(),
                                _ => self.delete_pages(ctx),
                            }
                        }
                    }
                });
            }
            self.thumb_list(ui, pal);
        });
    }

    fn thumb_list(&mut self, ui: &mut Ui, pal: &Pal) {
        let ctx = ui.ctx().clone();
        let now = ctx.input(|i| i.time);
        // layout, as in the web version: 132px wide (portrait pages narrower), 6px to the number,
        // 14px between items, 10px padding on top and 24px below
        let mut tops = Vec::with_capacity(self.pages.len());
        let mut sizes = Vec::with_capacity(self.pages.len());
        let mut y = 10.0;
        for pg in &self.pages {
            let (w, h) = self.disp(pg);
            let tw = if w >= h { 132.0 } else { (132.0 * w / h).round() };
            let th = (tw * h / w).round();
            tops.push(y);
            sizes.push(vec2(tw, th));
            y += th + 6.0 + 16.0 + 14.0;
        }
        let total = y - 14.0 + 24.0;
        let mut sa = ScrollArea::vertical().id_salt("thumbs").auto_shrink([false, false]).scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::VisibleWhenNeeded);
        if let Some(i) = self.side_reveal.take() {
            if let Some(t) = tops.get(i) {
                sa = sa.vertical_scroll_offset((t - 120.0).max(0.0));
            }
        }
        let mut clicked: Option<(usize, Modifiers)> = None;
        let mut menu_for: Option<(usize, Pos2)> = None;
        let mut drag_start: Option<usize> = None;
        let mut drag_over: Option<usize> = None;
        let mut released = false;
        let mut empty_click = false;
        let mut thumb_wants: Vec<ThumbKey> = vec![];
        let mut touched: Vec<ThumbKey> = vec![];
        let deleting = self.deleting.clone();
        sa.show_viewport(ui, |ui, vp| {
            let (rect, bg_resp) = ui.allocate_exact_size(vec2(ui.available_width(), total), Sense::click());
            if bg_resp.clicked() {
                empty_click = true;
            }
            let mut painter = ui.painter().clone();
            let open_k = theme::ease_out(((now - self.doc_t0) / 0.5) as f32);
            if open_k < 1.0 {
                painter.set_opacity(open_k);
            }
            let first = tops.partition_point(|t| *t + 400.0 < vp.min.y);
            let ptr = ctx.input(|i| i.pointer.hover_pos());
            for i in first..self.pages.len() {
                if tops[i] > vp.max.y + 300.0 {
                    break;
                }
                let pg = &self.pages[i];
                let id = pg.id;
                let sz = sizes[i];
                // reorder slide (FLIP): when a thumbnail's place changes, it glides there
                let target = tops[i];
                let entry = self.thumb_pos.entry(id).or_insert((target, 0.0, -10.0));
                if (entry.0 - target).abs() > 0.5 {
                    let cur_off = entry.1 * (1.0 - theme::ease_out(((now - entry.2) / 0.38) as f32));
                    *entry = (target, entry.0 + cur_off - target, now);
                }
                let flip = entry.1 * (1.0 - theme::ease_out(((now - entry.2) / 0.38) as f32));
                if flip.abs() > 0.1 {
                    ctx.request_repaint();
                }
                // new thumbnails rise in
                let seen = *self.seen.entry(id).or_insert(now);
                let rise = theme::ease_out(((now - seen) / 0.4) as f32);
                if rise < 1.0 {
                    ctx.request_repaint();
                }
                let del_k = deleting.as_ref().filter(|(ids, _)| ids.contains(&id)).map(|(_, t0)| theme::ease_out(((now - t0) / 0.22) as f32)).unwrap_or(0.0);
                let top = rect.min.y + target + flip + 10.0 * (1.0 - rise);
                let box_r = Rect::from_min_size(pos2((rect.center().x - sz.x / 2.0).round(), top.round()), sz);
                let item = Rect::from_min_max(box_r.min - vec2(10.0, 4.0), pos2(box_r.max.x + 10.0, box_r.max.y + 6.0 + 16.0 + 4.0));
                let resp = ui.interact(item, Id::new(("th", id)), Sense::click_and_drag());
                let sel = self.sel.contains(&id);
                let cur = i == self.cur;
                let hov = theme::anim(&ctx, resp.id.with("h"), if resp.hovered() { 1.0 } else { 0.0 }, 0.2, theme::ease_out);
                let sel_t = theme::anim(&ctx, resp.id.with("s"), if sel { 1.0 } else { 0.0 }, 0.2, theme::ease_out);
                let cur_t = theme::anim(&ctx, resp.id.with("c"), if cur { 1.0 } else { 0.0 }, 0.2, theme::ease_out);
                let dragged = matches!(&self.drag, Drag::Thumbs { ids, .. } if ids.contains(&id));
                let alpha = rise * (1.0 - del_k) * if dragged { 0.3 } else { 1.0 };
                let mut p = painter.clone();
                p.multiply_opacity(alpha);
                let scale = 1.0 - 0.08 * del_k;
                let br = Rect::from_center_size(box_r.center() + vec2(0.0, -2.0 * hov), box_r.size() * scale);
                // shadows: a hairline ring and a soft drop shadow that deepens on hover; selected
                // thumbnails get an accent ring and glow instead
                let soft = |off: f32, blur: f32, spread: f32, c: Color32| {
                    let r = br.translate(vec2(0.0, off)).shrink(spread);
                    egui::epaint::Shadow { offset: [0, 0], blur: blur as u8, spread: 0, color: c }.as_shape(r, 4)
                };
                p.add(soft(1.0, 3.0, 0.0, Color32::from_black_alpha((26.0 * (1.0 - hov) * (1.0 - sel_t)) as u8)));
                p.add(soft(8.0, 20.0, 8.0, Color32::from_black_alpha((89.0 * hov * (1.0 - sel_t)) as u8)));
                p.add(soft(6.0 + 4.0 * hov, 18.0 + 4.0 * hov, 6.0 + 2.0 * hov, pal.acc.gamma_multiply(0.75 * sel_t)));
                p.rect_filled(br, 4.0, Color32::WHITE);
                if let Some((s, idx)) = pg.src {
                    let k = ThumbKey { src: s as u32, idx: idx as u32, rot: pg.rot };
                    if let Some(spin) = self.spin_at(id, now) {
                        self.draw_spin(&p, br, s, idx, spin);
                    } else if let Some(t) = self.thumbs.get(&k) {
                        p.image(t.tex.id(), br, Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), Color32::WHITE);
                        touched.push(k);
                    } else {
                        thumb_wants.push(k);
                    }
                    if !self.thumbs.contains_key(&k) {
                        thumb_wants.push(k);
                    }
                }
                p.rect_stroke(br, 4.0, Stroke::new(1.0 + sel_t, theme::lerp_c(pal.line2, pal.acc, sel_t)), StrokeKind::Outside);
                // page number pill
                let label = (i + 1).to_string();
                let fc = theme::lerp_c(theme::lerp_c(pal.faint, pal.ink, cur_t), pal.on_acc, sel_t);
                let font = if cur || sel { FontId::new(11.0, FontFamily::Name("medium".into())) } else { FontId::proportional(11.0) };
                let g = p.layout_no_wrap(label, font, fc);
                let lr = Rect::from_center_size(pos2(box_r.center().x, box_r.max.y + 6.0 + 8.0), vec2(g.size().x + 14.0, 16.0));
                let pill = theme::lerp_c(theme::lerp_c(Color32::TRANSPARENT, pal.hover, cur_t), pal.acc, sel_t);
                p.rect_filled(lr, 6.0, pill);
                p.galley(lr.center() - g.size() / 2.0, g, fc);
                if resp.clicked() {
                    clicked = Some((i, ctx.input(|i| i.modifiers)));
                }
                if resp.secondary_clicked() {
                    menu_for = Some((i, resp.interact_pointer_pos().unwrap_or(item.center())));
                }
                if self.edit && resp.drag_started() {
                    drag_start = Some(i);
                }
                if resp.hovered() {
                    ctx.set_cursor_icon(CursorIcon::Default);
                }
            }
            if let (Drag::Thumbs { .. }, Some(p)) = (&self.drag, ptr) {
                let rel = p.y - rect.min.y;
                let mut at = self.pages.len();
                for (k, t) in tops.iter().enumerate() {
                    if rel < t + sizes[k].y / 2.0 {
                        at = k;
                        break;
                    }
                }
                drag_over = Some(at);
                let ly = if at < tops.len() { rect.min.y + tops[at] - 9.0 } else { rect.min.y + tops.last().copied().unwrap_or(0.0) + sizes.last().map(|s| s.y).unwrap_or(0.0) + 6.0 + 16.0 + 6.0 };
                let lr = Rect::from_min_max(pos2(rect.min.x + 24.0, ly - 1.5), pos2(rect.max.x - 24.0, ly + 1.5));
                painter.rect_filled(lr.expand(3.0), 5.0, pal.acc_soft);
                painter.rect_filled(lr, 2.0, pal.acc);
                let clip = ui.clip_rect();
                if p.y < clip.min.y + 40.0 {
                    ui.scroll_with_delta(vec2(0.0, 12.0));
                } else if p.y > clip.max.y - 40.0 {
                    ui.scroll_with_delta(vec2(0.0, -12.0));
                }
                ctx.request_repaint();
            }
            released = ctx.input(|i| i.pointer.primary_released());
        });
        self.side_thumb_wants = thumb_wants;
        // thumbnails on screen in the sidebar count as in use, so the cache never drops them
        for k in touched {
            if let Some(t) = self.thumbs.get_mut(&k) {
                t.used = self.frame;
            }
        }
        if let Some((i, m)) = clicked {
            let id = self.pages[i].id;
            if m.shift && self.sel_anchor.is_some() {
                if let Some(a) = self.sel_anchor.and_then(|a| self.pages.iter().position(|p| p.id == a)) {
                    self.sel = self.pages[a.min(i)..=a.max(i)].iter().map(|p| p.id).collect();
                }
            } else if m.command {
                if !self.sel.remove(&id) {
                    self.sel.insert(id);
                }
                self.sel_anchor = Some(id);
            } else {
                if self.sel.len() == 1 && self.sel.contains(&id) {
                    self.sel.clear();
                } else {
                    self.sel = [id].into();
                }
                self.sel_anchor = Some(id);
                self.goto(&ctx, i);
                self.side_reveal = None;
            }
        } else if empty_click {
            self.sel.clear();
        }
        if let Some((i, at)) = menu_for {
            let id = self.pages[i].id;
            if !self.sel.contains(&id) {
                self.sel = [id].into();
                self.sel_anchor = Some(id);
            }
            self.page_menu(&ctx, i, at);
        }
        if let Some(i) = drag_start {
            let id = self.pages[i].id;
            let ids: Vec<u64> = if self.sel.contains(&id) { self.pages.iter().filter(|p| self.sel.contains(&p.id)).map(|p| p.id).collect() } else { vec![id] };
            self.drag = Drag::Thumbs { ids, over: None };
        }
        if let Drag::Thumbs { over, .. } = &mut self.drag {
            if drag_over.is_some() {
                *over = drag_over;
            }
        }
        if released {
            if let Drag::Thumbs { ids, over: Some(at) } = std::mem::replace(&mut self.drag, Drag::None) {
                let moving: Vec<Page> = self.pages.iter().filter(|p| ids.contains(&p.id)).cloned().collect();
                let before = self.pages[..at.min(self.pages.len())].iter().filter(|p| ids.contains(&p.id)).count();
                let mut rest: Vec<Page> = self.pages.iter().filter(|p| !ids.contains(&p.id)).cloned().collect();
                let at = (at - before).min(rest.len());
                rest.splice(at..at, moving);
                if rest.iter().map(|p| p.id).ne(self.pages.iter().map(|p| p.id)) {
                    self.snapshot();
                    self.pages = rest;
                }
            } else if matches!(self.drag, Drag::Thumbs { .. }) {
                self.drag = Drag::None;
            }
        }
    }

    /// The right-click menu for pages (sidebar), with the web version's items.
    fn page_menu(&mut self, ctx: &Context, i: usize, at: Pos2) {
        let n = self.sel.len().max(1);
        let many = if n > 1 { format!(" {n} pages") } else { String::new() };
        let export = format!("Export{}…", if n > 1 { many.as_str() } else { " page" });
        let items = if !self.edit {
            vec![item(export, "Ctrl E", Act::ExportSel), sep(), item("Edit pages", "E", Act::EditOn)]
        } else {
            let last = self.last_selected().max(i);
            vec![
                item("Rotate left", "[", Act::RotL),
                item("Rotate right", "]", Act::RotR),
                item(format!("Duplicate{many}"), "Ctrl D", Act::Dup),
                sep(),
                item("Insert blank page after", "", Act::Blank(last)),
                item("Insert PDF after…", "", Act::InsertPdf(last + 1)),
                sep(),
                item(export, "", Act::ExportSel),
                sep(),
                MenuItem { danger: true, ..item(format!("Delete{many}"), "Del", Act::Delete) },
            ]
        };
        self.menu = Some(Menu { at, items, t0: ctx.input(|i| i.time) });
    }

    /// The right-click menu on a page in edit mode: for a mark, or for the page.
    fn view_menu(&mut self, ctx: &Context, at: Pos2) {
        let Some((pid, mark)) = self.ctx_target else { return };
        let Some(i) = self.pages.iter().position(|p| p.id == pid) else { return };
        let items = if let Some(mid) = mark {
            self.mark_sel = Some((pid, mid));
            vec![
                item("Copy", "Ctrl C", Act::CopyMark(pid, mid)),
                item("Duplicate", "Ctrl D", Act::DupMark(pid, mid)),
                item("Bring to front", "", Act::Front(pid, mid)),
                sep(),
                MenuItem { danger: true, ..item("Delete", "Del", Act::DelMark(pid, mid)) },
            ]
        } else {
            self.sel = [pid].into();
            vec![
                MenuItem { disabled: self.clip.is_none(), ..item("Paste", "Ctrl V", Act::Paste(pid)) },
                sep(),
                item("Rotate page right", "]", Act::RotR),
                item("Insert blank page after", "", Act::Blank(i)),
                item("Insert PDF after…", "", Act::InsertPdf(i + 1)),
                sep(),
                MenuItem { danger: true, ..item("Delete page", "Del", Act::Delete) },
            ]
        };
        self.menu = Some(Menu { at, items, t0: ctx.input(|i| i.time) });
    }

    fn run_act(&mut self, ctx: &Context, a: Act) {
        match a {
            Act::CloseTab(id) => {
                if let Some(i) = self.tab_index(id) {
                    self.request_close_tab(ctx, i);
                }
            }
            Act::CloseOthers(id) => {
                let others: Vec<u64> = self.tabs.iter().filter(|t| t.id != id && t.closing.is_none()).map(|t| t.id).collect();
                if let Some(i) = self.tab_index(id) {
                    self.switch_tab(i);
                }
                let mut kept = 0;
                for o in others {
                    if let Some(i) = self.tab_index(o) {
                        if self.tab_dirty(i) {
                            kept += 1;
                        } else {
                            self.close_tab(ctx, i);
                        }
                    }
                }
                if kept > 0 {
                    self.toast(ctx, format!("Kept {kept} tab{} with unexported changes", if kept > 1 { "s" } else { "" }));
                }
            }
            Act::TabToWindow(id) => {
                if let Some(i) = self.tab_index(id) {
                    let p = if i == self.active { self.paths.clone() } else { self.tabs[i].doc.paths.clone() };
                    if let Some(first) = p.first() {
                        self.spawn_windows(std::slice::from_ref(first));
                        self.close_tab(ctx, i);
                    }
                }
            }
            Act::RotL => self.rotate(270),
            Act::RotR => self.rotate(90),
            Act::Dup => self.duplicate_pages(),
            Act::Blank(after) => self.insert_blank(ctx, after),
            Act::InsertPdf(at) => self.open_dialog(Some(at)),
            Act::ExportSel => self.open_export_sel(),
            Act::Delete => self.delete_pages(ctx),
            Act::EditOn => self.set_edit(ctx, true),
            Act::CopyMark(pid, mid) => {
                self.clip = self.mark(pid, mid).cloned();
                self.toast(ctx, "Copied");
            }
            Act::DupMark(pid, mid) => {
                let keep = self.clip.take();
                self.clip = self.mark(pid, mid).cloned();
                self.paste_mark(Some(pid));
                self.clip = keep;
            }
            Act::Front(pid, mid) => {
                self.snapshot();
                if let Some(p) = self.page_mut(pid) {
                    if let Some(k) = p.marks.iter().position(|m| m.id() == mid) {
                        let m = p.marks.remove(k);
                        p.marks.push(m);
                    }
                }
            }
            Act::DelMark(pid, mid) => {
                self.mark_sel = Some((pid, mid));
                self.delete_mark();
            }
            Act::Paste(pid) => self.paste_mark(Some(pid)),
        }
    }

    /// Draws the open context menu: springs out from where you clicked, closes on any click
    /// outside it, Esc or scrolling.
    fn menu_overlay(&mut self, ctx: &Context, pal: &Pal) {
        let Some(m) = &self.menu else { return };
        let now = ctx.input(|i| i.time);
        let age = (now - m.t0) as f32;
        let t = theme::spring((age / 0.2).min(1.0));
        let fade = (age / 0.12).min(1.0);
        if age < 0.25 {
            ctx.request_repaint();
        }
        // measure, then keep it on screen
        let font = FontId::proportional(13.0);
        let kfont = FontId::new(11.0, FontFamily::Name("medium".into()));
        let mut w: f32 = 210.0;
        let mut h = 10.0;
        for it in &m.items {
            if it.act.is_none() {
                h += 9.0;
                continue;
            }
            let lw = ctx.fonts(|f| f.layout_no_wrap(it.label.clone(), font.clone(), pal.ink).size().x);
            let kw = if it.kbd.is_empty() { 0.0 } else { ctx.fonts(|f| f.layout_no_wrap(it.kbd.to_string(), kfont.clone(), pal.faint).size().x) + 16.0 };
            w = w.max(lw + kw + 30.0);
            h += 32.0;
        }
        let screen = ctx.screen_rect();
        let x = m.at.x.min(screen.max.x - w - 8.0);
        let y = m.at.y.min(screen.max.y - h - 8.0);
        let origin = m.at;
        spring_layer(ctx, LayerId::new(Order::Foreground, Id::new("ctxmenu")), origin, t, 0.0, 0.96);
        let mut chosen = None;
        let mut inside = false;
        let r = Area::new(Id::new("ctxmenu")).order(Order::Foreground).fixed_pos(pos2(x, y)).show(ctx, |ui| {
            ui.multiply_opacity(fade);
            Frame::NONE.fill(pal.raise).stroke(Stroke::new(1.0, pal.line2)).corner_radius(12).inner_margin(Margin::same(5)).shadow(egui::epaint::Shadow { offset: [0, 12], blur: 32, spread: 0, color: Color32::from_black_alpha(if pal.dark { 150 } else { 50 }) }).show(ui, |ui| {
                ui.set_width(w - 10.0);
                ui.spacing_mut().item_spacing.y = 0.0;
                let hl = ui.painter().add(Shape::Noop);
                let mut hovered_r: Option<(Rect, bool)> = None;
                for (k, it) in m.items.iter().enumerate() {
                    let Some(act) = it.act else {
                        let (r, _) = ui.allocate_exact_size(vec2(w - 10.0, 9.0), Sense::hover());
                        ui.painter().hline(r.shrink2(vec2(6.0, 0.0)).x_range(), r.center().y, Stroke::new(1.0, pal.line));
                        continue;
                    };
                    let (r, resp) = ui.allocate_exact_size(vec2(w - 10.0, 32.0), if it.disabled { Sense::hover() } else { Sense::click() });
                    let danger = Color32::from_rgb(229, 72, 77);
                    if resp.hovered() && !it.disabled {
                        hovered_r = Some((r, it.danger));
                    }
                    let op = if it.disabled { 0.35 } else { 1.0 };
                    let c = if it.danger { danger } else { pal.ink };
                    ui.painter().text(pos2(r.min.x + 10.0, r.center().y), Align2::LEFT_CENTER, &it.label, font.clone(), c.gamma_multiply(op));
                    if !it.kbd.is_empty() {
                        ui.painter().text(pos2(r.max.x - 10.0, r.center().y), Align2::RIGHT_CENTER, it.kbd, kfont.clone(), pal.faint.gamma_multiply(op));
                    }
                    if resp.clicked() {
                        chosen = Some(act);
                    }
                }
                // the hover highlight glides from item to item
                let vis = theme::anim(ctx, Id::new("menu_hl_vis"), if hovered_r.is_some() { 1.0 } else { 0.0 }, 0.12, theme::ease_out);
                if let Some((r, danger)) = hovered_r {
                    let y = theme::anim(ctx, Id::new("menu_hl_y"), r.min.y, 0.18, theme::ease_out);
                    if vis < 0.05 {
                        theme::anim_set(ctx, Id::new("menu_hl_y"), r.min.y);
                    }
                    let c = if danger { Color32::from_rgb(229, 72, 77).gamma_multiply(0.1) } else { pal.hover };
                    ui.painter().set(hl, Shape::rect_filled(Rect::from_min_size(pos2(r.min.x, y), r.size()), 7.0, c.gamma_multiply(vis)));
                }
            });
        });
        if let Some(p) = ctx.input(|i| i.pointer.interact_pos()) {
            inside = r.response.rect.contains(p);
        }
        let pressed_outside = ctx.input(|i| i.pointer.any_pressed()) && !inside && age > 0.05;
        let esc = ctx.input(|i| i.key_pressed(Key::Escape));
        let scrolled = ctx.input(|i| i.smooth_scroll_delta != Vec2::ZERO);
        if let Some(a) = chosen {
            self.menu = None;
            theme::anim_reset(ctx, Id::new("menu"));
            self.run_act(ctx, a);
        } else if pressed_outside || esc || scrolled {
            self.menu = None;
        }
    }

    // ------------------------------------------------------------ viewer

    fn viewer(&mut self, ui: &mut Ui, pal: &Pal) {
        let ctx = ui.ctx().clone();
        let rect = ui.max_rect();
        let resized = (rect.size() - self.last_view_size).length() > 0.5;
        self.last_view_size = rect.size();
        self.view = rect;
        let ppp = ctx.pixels_per_point();
        let now = ctx.input(|i| i.time);
        if self.pages.is_empty() {
            self.empty_state(ui, pal);
            return;
        }
        let te = theme::anim(&ctx, Id::new("top_extra"), if self.edit { 48.0 } else { 0.0 }, 0.35, theme::spring);
        if (te - self.top_extra).abs() > 0.01 {
            let old = self.top_extra;
            self.top_extra = te;
            // only shift the content when the first page is in view
            if self.scroll.y > 2.0 {
                self.scroll.y += te - old;
            }
        }
        if let Some(a) = &self.anim {
            let t = ((now - a.t0) / a.dur) as f32;
            let (z, anchor, done) = (a.from + (a.to - a.from) * ease(t), a.anchor, t >= 1.0);
            let to = a.to;
            self.apply_zoom(if done { to } else { z }, Some(anchor), ppp);
            if done {
                self.anim = None;
                self.settle_t = now;
            }
            ctx.request_repaint();
        }
        // While the view is changing size (sidebar sliding, window being resized) the zoom holds
        // still and the page just glides to stay centred, staying sharp. Once the size settles,
        // the fit eases to its new value in one smooth step.
        let first_layout = self.level == 0;
        if resized {
            self.resize_t = now;
        }
        if let (Some(f), None) = (self.fit, &self.anim) {
            let z = self.fit_value(f);
            if (z - self.zoom).abs() > 1e-3 {
                if first_layout {
                    self.do_fit(&ctx, f, false);
                } else if now - self.resize_t > 0.05 {
                    self.do_fit(&ctx, f, true);
                } else {
                    ctx.request_repaint_after(std::time::Duration::from_millis(40));
                }
            }
        }
        let (rects, total) = self.layout(self.zoom, ppp);
        let resp = ui.interact(rect, Id::new("view"), Sense::click_and_drag());
        let (scroll_d, zoom_d) = ctx.input(|i| (i.smooth_scroll_delta, i.zoom_delta()));
        if resp.contains_pointer() && self.editing.is_none() {
            if zoom_d != 1.0 {
                // one wheel notch ≈ 12%; trackpad pinches stay proportional
                let f = zoom_d.powf(0.35).clamp(0.85, 1.18);
                self.fit = None;
                self.zoom_to(&ctx, self.pending_zoom() * f, None, 0.12);
            } else if scroll_d != Vec2::ZERO {
                self.scroll -= scroll_d;
                self.clamp_scroll(total);
                self.page_hud = now;
            }
        } else if resp.contains_pointer() && scroll_d != Vec2::ZERO {
            self.scroll -= scroll_d;
            self.clamp_scroll(total);
        }
        self.clamp_scroll(total);
        let new_cur = Self::page_at(&rects, self.scroll.y + rect.height() * 0.35);
        if new_cur != self.cur && !matches!(self.drag, Drag::Thumbs { .. }) {
            self.cur = new_cur;
            self.page_input = (self.cur + 1).to_string();
            if self.sel.is_empty() {
                self.side_reveal_soft();
            }
        }
        // settle the render level once zooming has stopped; the zoom is snapped to the level so
        // tiles match the drawn page pixel for pixel
        let lvl = (self.zoom * 1e5).round() as u32;
        if self.anim.is_none() && (now - self.settle_t > 0.1 || self.level == 0) {
            if lvl != self.level {
                self.prev_level = if self.level == 0 { lvl } else { self.level };
                self.level = lvl;
            }
            self.zoom = self.level as f32 / 1e5;
        } else {
            ctx.request_repaint_after(std::time::Duration::from_millis(110));
        }
        let mut painter = ui.painter_at(rect);
        let off = rect.min.to_vec2() - self.scroll;
        // every new page pops in (fades up, grows from 96%); deleted ones fade and shrink away
        let base_painter = painter.clone();
        let page_fx = |app: &App, id: u64| -> (f32, f32) {
            let pop = app.page_seen.get(&id).map(|t| theme::ease_out(((now - t) / 0.45) as f32)).unwrap_or(1.0);
            let del = app.deleting.as_ref().filter(|(ids, _)| ids.contains(&id)).map(|(_, t0)| theme::ease_out(((now - t0) / 0.22) as f32)).unwrap_or(0.0);
            ((0.96 + 0.04 * pop) * (1.0 - 0.03 * del), pop * (1.0 - del))
        };
        let first = Self::page_at(&rects, self.scroll.y - 40.0);
        let mut visible = vec![];
        let snap = |p: Pos2| pos2((p.x * ppp).round() / ppp, (p.y * ppp).round() / ppp);
        for i in first..self.pages.len() {
            let r0 = rects[i].translate(off);
            if r0.min.y > rect.max.y + 40.0 {
                break;
            }
            // whole device pixels, so tiles land exactly on the screen's pixel grid
            let r = Rect::from_min_size(snap(r0.min), r0.size());
            let (sc, _) = page_fx(self, self.pages[i].id);
            let r = if sc < 0.9999 { Rect::from_center_size(r.center(), r.size() * sc) } else { r };
            visible.push((i, r));
        }
        let mut touched_tiles = vec![];
        let mut touched_thumbs = vec![];
        for &(i, r) in &visible {
            let pg = &self.pages[i];
            let (_, op) = page_fx(self, pg.id);
            if op < 1.0 {
                ctx.request_repaint();
            }
            painter = base_painter.clone();
            painter.multiply_opacity(op);
            if let (Some(spin), Some((s, idx))) = (self.spin_at(pg.id, now), pg.src) {
                // turning after a rotate: show the previous picture spinning into place
                self.draw_spin(&painter, r, s, idx, spin);
                ctx.request_repaint();
                continue;
            }
            painter.add(egui::epaint::Shadow { offset: [0, 8], blur: 24, spread: 0, color: Color32::from_black_alpha(if pal.dark { 80 } else { 30 }) }.as_shape(r, 3));
            painter.add(egui::epaint::Shadow { offset: [0, 1], blur: 2, spread: 0, color: Color32::from_black_alpha(15) }.as_shape(r, 3));
            painter.rect_filled(r, 3.0, Color32::WHITE);
            painter.rect_stroke(r, 3.0, Stroke::new(1.0, Color32::from_black_alpha(13)), StrokeKind::Outside);
            if let Some((s, idx)) = pg.src {
                let tk = ThumbKey { src: s as u32, idx: idx as u32, rot: pg.rot };
                // the small preview is only a stand-in when the sharp version is late (fast
                // scrolling, zooming); normally pages go straight from blank to sharp
                let since = *self.vis_since.entry(pg.id).or_insert(now);
                let fw_now = self.page_px(pg, self.level, ppp);
                let sharp_ready = self.level != 0 && self.tiles.keys().any(|k| k.src == s as u32 && k.idx == idx as u32 && k.rot == pg.rot && (k.level == fw_now || k.level == self.page_px(pg, self.prev_level, ppp)));
                let late = now - since > 0.12 || self.anim.is_some();
                match self.thumbs.get(&tk) {
                    Some(t) if !sharp_ready && late => {
                        let a = theme::ease_out(((now - t.born.max(since + 0.12)) / 0.2) as f32);
                        painter.image(t.tex.id(), r, Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), Color32::WHITE.gamma_multiply(a));
                        touched_thumbs.push(tk);
                        if a < 1.0 {
                            ctx.request_repaint();
                        }
                    }
                    Some(_) => touched_thumbs.push(tk),
                    None => {}
                }
                if !sharp_ready {
                    shimmer(&painter, r, now);
                    ctx.request_repaint_after(std::time::Duration::from_millis(16));
                }
                let levels: &[u32] = if self.prev_level != self.level { &[self.prev_level, self.level] } else { &[self.level] };
                for &lv in levels {
                    if lv == 0 {
                        continue;
                    }
                    let (pw, ph) = self.disp(pg);
                    let fw = self.page_px(pg, lv, ppp) as f32;
                    let fh = (ph * fw / pw).round().max(1.0);
                    let k = r.width() / fw;
                    let vr = r.intersect(rect);
                    if vr.width() <= 0.0 || vr.height() <= 0.0 {
                        continue;
                    }
                    let tx0 = ((vr.min.x - r.min.x) / k / TILE as f32).floor().max(0.0) as i32;
                    let tx1 = (((vr.max.x - r.min.x) / k - 0.01) / TILE as f32).floor().min((fw / TILE as f32).ceil() - 1.0) as i32;
                    let ty0 = ((vr.min.y - r.min.y) / k / TILE as f32).floor().max(0.0) as i32;
                    let ty1 = (((vr.max.y - r.min.y) / k - 0.01) / TILE as f32).floor().min((fh / TILE as f32).ceil() - 1.0) as i32;
                    for ty in ty0..=ty1 {
                        for tx in tx0..=tx1 {
                            let key = TileKey { src: s as u32, idx: idx as u32, rot: pg.rot, level: fw as u32, tx: tx as u16, ty: ty as u16 };
                            if let Some(t) = self.tiles.get(&key) {
                                let tw = (fw - (tx * TILE) as f32).min(TILE as f32);
                                let th = (fh - (ty * TILE) as f32).min(TILE as f32);
                                let tr = Rect::from_min_size(r.min + vec2((tx * TILE) as f32, (ty * TILE) as f32) * k, vec2(tw, th) * k);
                                // fresh tiles fade in instead of popping
                                let fa = theme::ease_out(((now - t.born) / 0.18) as f32);
                                if fa < 1.0 {
                                    ctx.request_repaint();
                                }
                                painter.image(t.tex.id(), tr, Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), Color32::WHITE.gamma_multiply(fa));
                                touched_tiles.push(key);
                            }
                        }
                    }
                }
            }
            // highlights and search matches, multiplied into the page like marker ink
            let base = self.base(pg);
            let to_rect = |q: &[f32; 4]| Rect::from_two_pos(Self::to_screen(pg.rot, base, r, [q[0], q[1]]), Self::to_screen(pg.rot, base, r, [q[0] + q[2], q[1] + q[3]]));
            let mut quads = vec![];
            for m in &pg.marks {
                if let Mark::Highlight { r: q, color, .. } = m {
                    quads.push(multiply::Quad { rect: to_rect(q), color: c32(*color), strength: 0.42, radius: 1.5 });
                }
            }
            if let Drag::Rect { pid, tool: Tool::Highlight, a, b } = &self.drag {
                if *pid == pg.id {
                    let spans = self.text_span(pg, *a, *b).unwrap_or_else(|| vec![[a[0].min(b[0]), a[1].min(b[1]), (a[0] - b[0]).abs(), (a[1] - b[1]).abs()]]);
                    for q in &spans {
                        quads.push(multiply::Quad { rect: to_rect(q), color: c32(self.color), strength: 0.42, radius: 1.5 });
                    }
                }
            }
            let mut ring = None;
            if let Some((pid, all, cur)) = &self.find.rects {
                if *pid == pg.id {
                    let s = r.width() / self.disp(pg).0;
                    let pad = 1.0 * s;
                    for q in all {
                        quads.push(multiply::Quad { rect: to_rect(q).expand(pad), color: Color32::from_rgb(255, 216, 77), strength: 0.5, radius: 2.0 * s.min(1.5) });
                    }
                    // the current match pops in: scales down from 125% and fades up
                    let pt = ((now - self.find.pulse) as f32 / 0.7).clamp(0.0, 1.0);
                    if pt < 1.0 {
                        ctx.request_repaint();
                    }
                    let grow = 1.0 + 0.25 * (1.0 - theme::ease_out(pt));
                    let strength = 0.7 * (pt / 0.6).min(1.0);
                    let mut union = Rect::NOTHING;
                    for q in cur {
                        let hr = to_rect(q).expand(pad);
                        union = union.union(hr);
                        quads.push(multiply::Quad { rect: Rect::from_center_size(hr.center(), hr.size() * grow), color: Color32::from_rgb(255, 159, 26), strength, radius: 2.0 * s.min(1.5) });
                    }
                    if union.is_positive() {
                        ring = Some((union, pt));
                    }
                }
            }
            if !quads.is_empty() {
                painter.add(multiply::callback(rect, quads));
            }
            self.draw_marks(&ctx, &painter, pg, r, pal);
            if let Some((u, pt)) = ring {
                painter.rect_stroke(u.expand(1.0), 3.0, Stroke::new(2.0, Color32::from_rgba_unmultiplied(255, 159, 26, (102.0 * pt) as u8)), StrokeKind::Outside);
            }
        }
        for k in touched_tiles {
            if let Some(t) = self.tiles.get_mut(&k) {
                t.used = self.frame;
            }
        }
        for k in touched_thumbs {
            if let Some(t) = self.thumbs.get_mut(&k) {
                t.used = self.frame;
            }
        }
        if cfg!(debug_assertions) && std::env::var_os("PREVI_TRACE").is_some() {
            if let Some((_, r)) = visible.first() {
                eprintln!("TRACE t={:.3} zoom={:.4} x={:.1} w={:.1} view_w={:.1}", now, self.zoom, r.min.x, r.width(), rect.width());
            }
        }
        self.visible = visible.iter().map(|(i, r)| (*i, *r)).collect();
        let vis_ids: HashSet<u64> = visible.iter().map(|(i, _)| self.pages[*i].id).collect();
        self.vis_since.retain(|id, _| vis_ids.contains(id));

        self.view_input(&ctx, &resp, &rects, off, pal);
        self.text_editor(ui, &rects, off, pal);
        self.scrollbars(ui, &rects, total, pal);
        if self.find.want_jump {
            self.jump_to_hit(&ctx, &rects);
        }
        if resp.secondary_clicked() && self.edit {
            if let Some(p) = resp.interact_pointer_pos() {
                self.view_menu(&ctx, p);
            }
        }
    }

    fn side_reveal_soft(&mut self) {
        if self.sidebar {
            self.side_reveal_pending = Some(self.cur);
        }
    }

    fn draw_marks(&self, ctx: &Context, p: &Painter, pg: &Page, r: Rect, pal: &Pal) {
        let base = self.base(pg);
        let (dw, _) = self.disp(pg);
        let s = r.width() / dw;
        let ang = (pg.rot as f32).to_radians();
        for m in &pg.marks {
            let selected = self.mark_sel == Some((pg.id, m.id()));
            match m {
                Mark::Text { x, y, text, size, color, id } => {
                    if self.editing == Some((pg.id, *id)) {
                        continue;
                    }
                    let font = FontId::new(size * s, FontFamily::Name("mark".into()));
                    for (n, line) in text.split('\n').enumerate() {
                        let pos = Self::to_screen(pg.rot, base, r, [x + model::TEXT_PAD, y + model::TEXT_PAD + n as f32 * model::LINE * size]);
                        let g = ctx.fonts(|f| f.layout_no_wrap(line.to_string(), font.clone(), c32(*color)));
                        p.add(egui::epaint::TextShape::new(pos, g, c32(*color)).with_angle(ang));
                    }
                }
                Mark::Ink { pts, width, color, .. } => {
                    let mut line = vec![];
                    let segs = model::smooth(pts);
                    if segs.is_empty() {
                        line.extend(pts.iter().map(|q| Self::to_screen(pg.rot, base, r, *q)));
                    } else {
                        line.push(Self::to_screen(pg.rot, base, r, segs[0][0]));
                        for sg in segs {
                            for k in 1..=6 {
                                let t = k as f32 / 6.0;
                                let u = 1.0 - t;
                                let q = [
                                    u * u * u * sg[0][0] + 3.0 * u * u * t * sg[1][0] + 3.0 * u * t * t * sg[2][0] + t * t * t * sg[3][0],
                                    u * u * u * sg[0][1] + 3.0 * u * u * t * sg[1][1] + 3.0 * u * t * t * sg[2][1] + t * t * t * sg[3][1],
                                ];
                                line.push(Self::to_screen(pg.rot, base, r, q));
                            }
                        }
                    }
                    let w = (width * s).max(1.0);
                    let c = c32(*color);
                    if selected {
                        p.add(Shape::line(line.clone(), Stroke::new(w + 4.0, pal.acc_soft)));
                    }
                    if let (Some(a), Some(b)) = (line.first(), line.last()) {
                        p.circle_filled(*a, w / 2.0, c);
                        p.circle_filled(*b, w / 2.0, c);
                    }
                    p.add(Shape::line(line, Stroke::new(w, c)));
                }
                Mark::Highlight { .. } => {}
                Mark::Redact { r: q, .. } => {
                    let a = Self::to_screen(pg.rot, base, r, [q[0], q[1]]);
                    let b = Self::to_screen(pg.rot, base, r, [q[0] + q[2], q[1] + q[3]]);
                    let rr = Rect::from_two_pos(a, b);
                    p.rect_filled(rr, 0.0, Color32::BLACK);
                    if self.edit {
                        let pc = p.with_clip_rect(rr.intersect(p.clip_rect()));
                        let mut x = rr.min.x - rr.height();
                        while x < rr.max.x {
                            pc.line_segment([pos2(x, rr.max.y), pos2(x + rr.height(), rr.min.y)], Stroke::new(3.0, theme::white_a(16)));
                            x += 12.0;
                        }
                    }
                }
            }
            if selected && !matches!(m, Mark::Ink { .. }) {
                let b = Self::bbox(ctx, m);
                let a = Self::to_screen(pg.rot, base, r, [b[0], b[1]]);
                let c = Self::to_screen(pg.rot, base, r, [b[0] + b[2], b[1] + b[3]]);
                let br = Rect::from_two_pos(a, c).expand(2.0);
                p.rect_stroke(br, 2.0, Stroke::new(1.5, pal.acc), StrokeKind::Outside);
                let h = Self::to_screen(pg.rot, base, r, [b[0] + b[2], b[1] + b[3]]);
                let hr = Rect::from_center_size(h + (h - br.center()).normalized() * 3.0, vec2(10.0, 10.0));
                p.rect(hr, 3.0, pal.panel, Stroke::new(1.5, pal.acc), StrokeKind::Inside);
            }
        }
    }

    fn page_under(&self, p: Pos2) -> Option<(usize, Rect)> {
        self.visible.iter().find(|(_, r)| r.expand(6.0).contains(p)).copied()
    }

    fn view_input(&mut self, ctx: &Context, resp: &Response, rects: &[Rect], off: Vec2, _pal: &Pal) {
        let (pressed, down, released, pos, dbl, sec) = ctx.input(|i| (i.pointer.primary_pressed(), i.pointer.primary_down(), i.pointer.primary_released(), i.pointer.interact_pos(), i.pointer.button_double_clicked(PointerButton::Primary), i.pointer.secondary_pressed()));
        let Some(pos) = pos else { return };
        // the middle button drags the view around; the left button never moves the page
        let (mid_pressed, mid_down) = ctx.input(|i| (i.pointer.button_pressed(PointerButton::Middle), i.pointer.button_down(PointerButton::Middle)));
        if mid_pressed && resp.contains_pointer() {
            self.drag = Drag::Pan { last: pos };
        }
        if let Drag::Pan { last } = &mut self.drag {
            if mid_down {
                let d = pos - *last;
                *last = pos;
                self.scroll -= d;
                ctx.set_cursor_icon(CursorIcon::Grabbing);
            } else {
                self.drag = Drag::None;
            }
            return;
        }
        if sec && resp.contains_pointer() {
            self.ctx_target = self.page_under(pos).map(|(i, r)| {
                let pg = &self.pages[i];
                let q = Self::to_page(pg.rot, self.base(pg), r, pos);
                let s = r.width() / self.disp(pg).0;
                let m = self.hit_mark(ctx, pg, q, 4.0 / s);
                (pg.id, m)
            });
            if let Some((pid, Some(m))) = self.ctx_target {
                if self.edit {
                    self.mark_sel = Some((pid, m));
                }
            }
        }
        // double-click a text mark to edit it (egui reports the double click on release)
        if dbl && self.edit && self.editing.is_none() && resp.contains_pointer() {
            if let Some((i, r)) = self.page_under(pos) {
                let pg = self.pages[i].clone();
                let q = Self::to_page(pg.rot, self.base(&pg), r, pos);
                let s = r.width() / self.disp(&pg).0;
                if let Some(mid) = self.hit_mark(ctx, &pg, q, 4.0 / s) {
                    if matches!(self.mark(pg.id, mid), Some(Mark::Text { .. })) {
                        // a double click shouldn't leave a "move" step behind
                        if let Drag::Move { moved: false, .. } = self.drag {
                            self.drag = Drag::None;
                        }
                        self.mark_sel = Some((pg.id, mid));
                        self.start_editing(pg.id, mid);
                        return;
                    }
                }
            }
        }
        if pressed && resp.contains_pointer() && !matches!(self.drag, Drag::Scrollbar { .. }) {
            if self.editing.is_some() {
                // a click outside the text box ends editing
                if !self.edit_rect.map(|r| r.contains(pos)).unwrap_or(false) {
                    self.commit_text();
                } else {
                    return;
                }
            }
            let hit = self.page_under(pos);
            if !self.edit || hit.is_none() {
                if self.edit {
                    self.mark_sel = None;
                }
                return;
            }
            let (i, r) = hit.unwrap();
            let pg = self.pages[i].clone();
            let base = self.base(&pg);
            let s = r.width() / self.disp(&pg).0;
            let q = Self::to_page(pg.rot, base, r, pos);
            match self.tool {
                Tool::Select | Tool::Text => {
                    // resize handle of the selected mark?
                    if let Some((pid, mid)) = self.mark_sel {
                        if pid == pg.id {
                            if let Some(m) = self.mark(pid, mid).cloned() {
                                if !matches!(m, Mark::Ink { .. }) {
                                    let b = Self::bbox(ctx, &m);
                                    let h = Self::to_screen(pg.rot, base, r, [b[0] + b[2], b[1] + b[3]]);
                                    if h.distance(pos) < 10.0 {
                                        self.drag = Drag::Resize { pid, mid, w0: b[2], start: m, from: q, moved: false };
                                        return;
                                    }
                                }
                            }
                        }
                    }
                    if let Some(mid) = self.hit_mark(ctx, &pg, q, 4.0 / s) {
                        self.mark_sel = Some((pg.id, mid));
                        let m = self.mark(pg.id, mid).cloned().unwrap();
                        if matches!(m, Mark::Text { .. }) && (dbl || self.tool == Tool::Text) {
                            self.start_editing(pg.id, mid);
                            return;
                        }
                        self.drag = Drag::Move { pid: pg.id, mid, start: m, from: q, moved: false };
                        return;
                    }
                    self.mark_sel = None;
                    if self.tool == Tool::Text {
                        self.snapshot();
                        let id = self.id();
                        let size = self.size;
                        let color = self.color;
                        if let Some(p) = self.page_mut(pg.id) {
                            p.marks.push(Mark::Text { id, x: q[0] - 2.0, y: q[1] - size * 0.6, text: String::new(), size, color });
                        }
                        self.edit_created = true;
                        self.start_editing(pg.id, id);
                    }
                }
                Tool::Draw => {
                    self.snapshot();
                    let id = self.id();
                    let (color, width) = (self.color, (self.size / 7.0).max(1.0));
                    if let Some(p) = self.page_mut(pg.id) {
                        p.marks.push(Mark::Ink { id, pts: vec![q], width, color });
                    }
                    self.drag = Drag::Ink { pid: pg.id, mid: id };
                }
                Tool::Highlight | Tool::Redact => {
                    if self.tool == Tool::Highlight {
                        self.want_chars(&pg);
                    }
                    self.drag = Drag::Rect { pid: pg.id, tool: self.tool, a: q, b: q };
                }
            }
            return;
        }
        if down {
            match &mut self.drag {
                Drag::Pan { last } => {
                    let d = pos - *last;
                    *last = pos;
                    self.scroll -= d;
                }
                Drag::Ink { .. } | Drag::Move { .. } | Drag::Resize { .. } | Drag::Rect { .. } => {
                    let pid = match &self.drag {
                        Drag::Ink { pid, .. } | Drag::Move { pid, .. } | Drag::Resize { pid, .. } | Drag::Rect { pid, .. } => *pid,
                        _ => unreachable!(),
                    };
                    let Some(i) = self.pages.iter().position(|p| p.id == pid) else { return };
                    let r = rects[i].translate(off);
                    let pg_rot = self.pages[i].rot;
                    let base = self.base(&self.pages[i]);
                    let s = r.width() / self.disp(&self.pages[i]).0;
                    let q = Self::to_page(pg_rot, base, r, pos);
                    let mut snap = false;
                    let mut new_mark: Option<(u64, Mark)> = None;
                    match &mut self.drag {
                        Drag::Ink { mid, .. } => {
                            let mid = *mid;
                            if let Some(Mark::Ink { pts, .. }) = self.mark_mut(pid, mid) {
                                if pts.last().map(|l| dist(*l, q) > 0.3 / s.max(0.1)).unwrap_or(true) {
                                    pts.push(q);
                                }
                            }
                        }
                        Drag::Move { mid, start, from, moved, .. } => {
                            let (dx, dy) = (q[0] - from[0], q[1] - from[1]);
                            if !*moved && (dx * dx + dy * dy).sqrt() * s < 2.0 {
                                return;
                            }
                            if !*moved {
                                *moved = true;
                                snap = true;
                            }
                            let mut m = start.clone();
                            m.offset(dx, dy);
                            new_mark = Some((*mid, m));
                        }
                        Drag::Resize { mid, start, from, w0, moved, .. } => {
                            let (dx, dy) = (q[0] - from[0], q[1] - from[1]);
                            if !*moved {
                                *moved = true;
                                snap = true;
                            }
                            let mut m = start.clone();
                            match &mut m {
                                Mark::Text { size, .. } => *size = (*size * (*w0 + dx) / w0.max(8.0)).clamp(4.0, 144.0).round(),
                                Mark::Highlight { r, .. } | Mark::Redact { r, .. } => {
                                    r[2] = (r[2] + dx).max(3.0);
                                    r[3] = (r[3] + dy).max(3.0);
                                }
                                _ => {}
                            }
                            new_mark = Some((*mid, m));
                        }
                        Drag::Rect { b, .. } => *b = q,
                        _ => {}
                    }
                    if snap {
                        self.snapshot();
                    }
                    if let Some((mid, m)) = new_mark {
                        if let Mark::Text { size, .. } = &m {
                            self.size = *size;
                        }
                        if let Some(x) = self.mark_mut(pid, mid) {
                            *x = m;
                        }
                    }
                }
                _ => {}
            }
        }
        if released {
            match std::mem::replace(&mut self.drag, Drag::None) {
                Drag::Ink { pid, mid } => {
                    if let Some(Mark::Ink { pts, .. }) = self.mark_mut(pid, mid) {
                        if pts.len() == 1 {
                            let p0 = pts[0];
                            pts.push([p0[0] + 0.01, p0[1] + 0.01]);
                        }
                        *pts = simplify(pts, 0.35);
                    }
                }
                Drag::Rect { pid, tool: Tool::Highlight, a, b } if dist(a, b) > 2.0 && self.pages.iter().find(|p| p.id == pid).and_then(|pg| self.text_span(pg, a, b)).is_some() => {
                    let pg = self.pages.iter().find(|p| p.id == pid).unwrap().clone();
                    let spans = self.text_span(&pg, a, b).unwrap();
                    self.snapshot();
                    let color = self.color;
                    let ids: Vec<u64> = spans.iter().map(|_| self.id()).collect();
                    if let Some(p) = self.page_mut(pid) {
                        for (q, id) in spans.into_iter().zip(ids) {
                            p.marks.push(Mark::Highlight { id, r: q, color });
                        }
                    }
                }
                Drag::Rect { pid, tool, a, b } => {
                    let r = [a[0].min(b[0]), a[1].min(b[1]), (a[0] - b[0]).abs(), (a[1] - b[1]).abs()];
                    if r[2] > 3.0 && r[3] > 3.0 {
                        self.snapshot();
                        let id = self.id();
                        let m = if tool == Tool::Redact { Mark::Redact { id, r } } else { Mark::Highlight { id, r, color: self.color } };
                        if let Some(p) = self.page_mut(pid) {
                            p.marks.push(m);
                        }
                    }
                }
                Drag::Thumbs { ids, over } => self.drag = Drag::Thumbs { ids, over },
                _ => {}
            }
        }
        // live redaction preview (highlights preview inside the page, multiplied)
        if let Drag::Rect { pid, tool: tool @ Tool::Redact, a, b } = &self.drag {
            if let Some(i) = self.pages.iter().position(|p| p.id == *pid) {
                let r = rects[i].translate(off);
                let pg = &self.pages[i];
                let base = self.base(pg);
                let s0 = Self::to_screen(pg.rot, base, r, *a);
                let s1 = Self::to_screen(pg.rot, base, r, *b);
                let pr = Rect::from_two_pos(s0, s1);
                let pal = theme::pal(ctx);
                let c = if *tool == Tool::Redact { Color32::BLACK } else { c32([self.color[0], self.color[1], self.color[2], 100]) };
                ctx.layer_painter(LayerId::new(Order::Middle, Id::new("draft"))).rect(pr, 1.0, c, Stroke::new(1.0, pal.acc), StrokeKind::Outside);
            }
        }
        if resp.contains_pointer() && self.edit {
            let icon = match self.tool {
                Tool::Text => CursorIcon::Text,
                Tool::Draw | Tool::Highlight | Tool::Redact => CursorIcon::Crosshair,
                Tool::Select => {
                    let over = self.page_under(pos).and_then(|(i, r)| {
                        let pg = &self.pages[i];
                        let q = Self::to_page(pg.rot, self.base(pg), r, pos);
                        self.hit_mark(ctx, pg, q, 4.0 / (r.width() / self.disp(pg).0))
                    });
                    if over.is_some() {
                        CursorIcon::Move
                    } else {
                        CursorIcon::Default
                    }
                }
            };
            ctx.set_cursor_icon(icon);
        } else if matches!(self.drag, Drag::Pan { .. }) {
            ctx.set_cursor_icon(CursorIcon::Grabbing);
        }
    }

    fn text_editor(&mut self, ui: &mut Ui, rects: &[Rect], off: Vec2, pal: &Pal) {
        self.edit_rect = None;
        let Some((pid, mid)) = self.editing else { return };
        let Some(i) = self.pages.iter().position(|p| p.id == pid) else {
            self.editing = None;
            return;
        };
        let Some(Mark::Text { x, y, size, color, .. }) = self.mark(pid, mid).cloned() else {
            self.editing = None;
            return;
        };
        let pg = &self.pages[i];
        let r = rects[i].translate(off);
        let s = r.width() / self.disp(pg).0;
        let pos = Self::to_screen(pg.rot, self.base(pg), r, [x, y]);
        let sz = Self::text_size(ui.ctx(), &self.edit_buf, size) * s;
        let er = Rect::from_min_size(pos, vec2(sz.x.max(60.0) + 24.0, sz.y.max(size * s * 1.3)));
        self.edit_rect = Some(er);
        ui.painter().rect(er.expand(1.0), 3.0, pal.acc_soft, Stroke::new(1.5, pal.acc), StrokeKind::Outside);
        let font = FontId::new(size * s, FontFamily::Name("mark".into()));
        let te = TextEdit::multiline(&mut self.edit_buf)
            .font(font)
            .text_color(c32(color))
            .frame(false)
            .margin(Margin::same((model::TEXT_PAD * s).round() as i8))
            .desired_width(f32::INFINITY)
            .desired_rows(1)
            .id(Id::new("mark_edit"));
        let resp = ui.put(er, te);
        if self.edit_focus {
            resp.request_focus();
            self.edit_focus = false;
        }
        if resp.lost_focus() || ui.input(|i| i.key_pressed(Key::Escape)) {
            let created = std::mem::take(&mut self.edit_created);
            let empty = self.edit_buf.trim().is_empty();
            self.commit_text();
            if created && empty {
                self.undo.pop();
            }
        }
    }

    fn scrollbars(&mut self, ui: &mut Ui, _rects: &[Rect], total: Vec2, pal: &Pal) {
        let view = self.view;
        if total.y <= view.height() + 1.0 {
            return;
        }
        let track = Rect::from_min_max(pos2(view.max.x - 12.0, view.min.y + 4.0), pos2(view.max.x - 2.0, view.max.y - 4.0));
        let resp = ui.interact(track, Id::new("vbar"), Sense::click_and_drag());
        let frac = view.height() / total.y;
        let th = (track.height() * frac).max(28.0);
        let max_scroll = total.y - view.height();
        let ty = track.min.y + (track.height() - th) * (self.scroll.y / max_scroll).clamp(0.0, 1.0);
        let thumb = Rect::from_min_size(pos2(track.min.x, ty), vec2(track.width(), th));
        let active = resp.hovered() || resp.dragged();
        let t = ui.ctx().animate_bool_with_time(Id::new("vbar_h"), active, 0.15);
        let w = 4.0 + 4.0 * t;
        let tr = Rect::from_min_max(pos2(track.max.x - w - 1.0, thumb.min.y), pos2(track.max.x - 1.0, thumb.max.y));
        ui.painter().rect_filled(tr, w / 2.0, theme::lerp_c(pal.faint.gamma_multiply(0.6), pal.mute, t));
        if resp.drag_started() {
            if let Some(p) = resp.interact_pointer_pos() {
                let grab = if thumb.contains(p) { p.y - thumb.min.y } else { th / 2.0 };
                self.drag = Drag::Scrollbar { grab };
            }
        }
        if let (Drag::Scrollbar { grab }, Some(p)) = (&self.drag, resp.interact_pointer_pos()) {
            if resp.dragged() {
                let f = (p.y - grab - track.min.y) / (track.height() - th);
                self.scroll.y = f.clamp(0.0, 1.0) * max_scroll;
                self.page_hud = ui.input(|i| i.time);
            }
        }
        if resp.drag_stopped() {
            self.drag = Drag::None;
        }
        if resp.clicked() {
            if let Some(p) = resp.interact_pointer_pos() {
                let f = (p.y - th / 2.0 - track.min.y) / (track.height() - th);
                self.scroll.y = f.clamp(0.0, 1.0) * max_scroll;
            }
        }
    }

    fn jump_to_hit(&mut self, ctx: &Context, rects: &[Rect]) {
        let Some(h) = self.find.hits.get(self.find.cur).cloned() else {
            self.find.want_jump = false;
            return;
        };
        let Some(i) = self.pages.iter().position(|p| p.id == h.pid) else {
            self.find.want_jump = false;
            return;
        };
        let r = rects[i];
        let target = match &self.find.rects {
            Some((pid, _, cur)) if *pid == h.pid && !cur.is_empty() => {
                let pg = &self.pages[i];
                let q = cur[0];
                let p = Self::to_screen(pg.rot, self.base(pg), r, [q[0], q[1]]);
                self.find.want_jump = false;
                p.y
            }
            _ => r.min.y + 40.0,
        };
        let vis = target > self.scroll.y + 60.0 && target < self.scroll.y + self.view.height() - 80.0;
        if !vis {
            self.scroll.y = target - self.view.height() / 2.0;
            let (_, total) = self.layout(self.zoom, ctx.pixels_per_point());
            self.clamp_scroll(total);
        }
    }

    // ------------------------------------------------------------ empty state

    fn empty_state(&mut self, ui: &mut Ui, pal: &Pal) {
        let ctx = ui.ctx().clone();
        let r = ui.max_rect();
        let over = ui.input(|i| !i.raw.hovered_files.is_empty());
        // the card rises in once, then reacts to hover and to files dragged over the window
        let rise_t = theme::anim_from(&ctx, Id::new("empty_rise"), -0.17, 1.0, 0.7, |t| t);
        let e = theme::ease_out((rise_t.max(0.0) / 0.857).min(1.0));
        let card = Rect::from_center_size(r.center() + vec2(0.0, 10.0 * (1.0 - e)), vec2(520.0_f32.min(r.width() - 48.0), 372.0));
        let hover = ui.rect_contains_pointer(card) || over;
        let spread = theme::anim(&ctx, Id::new("empty_spread"), if hover { 1.0 } else { 0.0 }, 0.5, theme::spring);
        let ov = theme::anim(&ctx, Id::new("empty_over"), if over { 1.0 } else { 0.0 }, 0.3, theme::spring);
        let p = ui.painter().clone();
        let op = e;
        let card = Rect::from_center_size(card.center(), card.size() * (1.0 + 0.015 * ov));
        // dashed border, filling with the accent when a file is dragged over
        p.rect_filled(card, 20.0, theme::lerp_c(Color32::TRANSPARENT, pal.acc_soft, ov.clamp(0.0, 1.0)).gamma_multiply(op));
        let bc = theme::lerp_c(pal.line2, pal.acc, ov.clamp(0.0, 1.0)).gamma_multiply(op);
        let pts = rounded_outline(card, 20.0);
        p.extend(Shape::dashed_line(&pts, Stroke::new(1.5, bc), 6.0, 5.0));

        // three paper sheets that fan out
        let stack = Rect::from_min_size(pos2(card.center().x - 75.0, card.min.y + 44.0), vec2(150.0, 116.0));
        let sheet = |left: f32, top: f32, rot_deg: f32, dx: f32, dy: f32, lines: &[(f32, bool)]| {
            let size = vec2(76.0, 98.0);
            let c = stack.min + vec2(left + size.x / 2.0 + dx, top + size.y / 2.0 + dy);
            let ang = rot_deg.to_radians();
            // shadow
            for k in 0..4 {
                let grow = 2.0 + k as f32 * 3.0;
                let poly = theme::rotated_rect(c + vec2(0.0, 6.0), size + vec2(grow, grow), 6.0 + grow / 2.0, ang);
                p.add(Shape::convex_polygon(poly, Color32::from_black_alpha((14.0 * op) as u8), Stroke::NONE));
            }
            let poly = theme::rotated_rect(c, size, 6.0, ang);
            p.add(Shape::convex_polygon(poly, pal.panel.gamma_multiply(op), Stroke::new(1.0, pal.line2.gamma_multiply(op))));
            let rot = emath::Rot2::from_angle(ang);
            let _ = rot;
            let mut y = -size.y / 2.0 + 13.0;
            for (w, acc) in lines {
                let x0 = -size.x / 2.0 + 11.0;
                let len = (size.x - 22.0) * w;
                let mid = c + rot * vec2(x0 + len / 2.0, y + 2.0);
                let bar = theme::rotated_rect(mid, vec2(len, 4.0), 2.0, ang);
                p.add(Shape::convex_polygon(bar, if *acc { pal.acc } else { pal.line2 }.gamma_multiply(op), Stroke::NONE));
                y += 10.0;
            }
        };
        let s = spread;
        sheet(12.0, 14.0, -9.0 - 6.0 * s, -8.0 * s, 2.0 * s, &[(1.0, false), (1.0, false), (0.7, false), (1.0, false)]);
        sheet(62.0, 14.0, 8.0 + 6.0 * s, 8.0 * s, 2.0 * s, &[(1.0, false), (0.6, false), (1.0, false), (1.0, false)]);
        sheet(37.0, 4.0, 0.0, 0.0, -6.0 * s, &[(0.55, true), (1.0, false), (1.0, false), (0.5, false), (1.0, false)]);

        let ty = stack.max.y + 20.0;
        p.text(pos2(card.center().x, ty + 14.0), Align2::CENTER_CENTER, "Open a PDF", FontId::new(24.0, FontFamily::Name("medium".into())), pal.ink.gamma_multiply(op));
        for (k, line) in ["Drop a file here, or pick one. Big documents open", "instantly and stay smooth while you scroll."].iter().enumerate() {
            p.text(pos2(card.center().x, ty + 46.0 + k as f32 * 21.0), Align2::CENTER_CENTER, *line, FontId::proportional(14.0), pal.mute.gamma_multiply(op));
        }
        let br = Rect::from_center_size(pos2(card.center().x, ty + 110.0), vec2(124.0, 38.0));
        let mut clicked = false;
        ui.scope_builder(UiBuilder::new().max_rect(br).layout(Layout::centered_and_justified(Direction::LeftToRight)), |ui| {
            ui.multiply_opacity(op);
            clicked = tbtn(ui, pal, None, "Choose file", Btn::Primary, true, false).clicked();
        });
        if clicked {
            self.open_dialog(None);
        }
        // shortcut hints with key chips
        let hints: [(&[&str], &str); 4] = [(&["Ctrl", "O"], "open"), (&["E"], "edit"), (&["Ctrl", "E"], "export"), (&["Ctrl", "F"], "find")];
        let pf = p.clone();
        let measure = |keys: &[&str], label: &str| -> f32 {
            let mut w = 0.0;
            for k in keys {
                w += pf.layout_no_wrap(k.to_string(), FontId::new(11.0, FontFamily::Name("medium".into())), pal.mute).size().x + 12.0 + 4.0;
            }
            w + pf.layout_no_wrap(label.to_string(), FontId::proportional(12.0), pal.faint).size().x + 2.0
        };
        let total: f32 = hints.iter().map(|(k, l)| measure(k, l)).sum::<f32>() + 16.0 * 3.0;
        let mut x = card.center().x - total / 2.0;
        let y = ty + 160.0;
        let mut pk = p.clone();
        pk.set_opacity(op);
        for (keys, label) in hints {
            for k in keys {
                x += kbd(&pk, pal, pos2(x, y), k) + 4.0;
            }
            let g = pk.layout_no_wrap(label.to_string(), FontId::proportional(12.0), pal.faint);
            let w = g.size().x;
            pk.galley(pos2(x + 2.0, y - g.size().y / 2.0), g, pal.faint);
            x += w + 2.0 + 16.0;
        }
        if let Some(err) = &self.fatal {
            p.text(card.center_bottom() + vec2(0.0, 24.0), Align2::CENTER_TOP, err, FontId::proportional(12.5), pal.danger);
        }
        if hover {
            ctx.set_cursor_icon(CursorIcon::Default);
        }
    }

    // ------------------------------------------------------------ floating edit toolbar

    fn edit_toolbar(&mut self, ctx: &Context, pal: &Pal) {
        let on = self.edit && !self.pages.is_empty();
        let t = theme::anim(ctx, Id::new("tb_move"), if on { 1.0 } else { 0.0 }, 0.35, theme::spring);
        let fade = theme::anim(ctx, Id::new("tb_fade"), if on { 1.0 } else { 0.0 }, 0.2, |x| x);
        if fade <= 0.001 {
            return;
        }
        let top = self.view.min.y + 14.0;
        let pivot = pos2(self.view.center().x, top);
        spring_layer(ctx, LayerId::new(Order::Foreground, Id::new("edit_tb")), pivot, t, -14.0, 0.97);
        let t = fade;
        Area::new(Id::new("edit_tb")).order(Order::Foreground).fixed_pos(pivot).pivot(Align2::CENTER_TOP).show(ctx, |ui| {
            ui.multiply_opacity(t);
            Frame::NONE.fill(pal.raise.gamma_multiply(0.94)).stroke(Stroke::new(1.0, pal.line2)).corner_radius(14).inner_margin(Margin::same(5)).shadow(egui::epaint::Shadow { offset: [0, 6], blur: 18, spread: 0, color: Color32::from_black_alpha(if pal.dark { 90 } else { 30 }) }).show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 2.0;
                    let tools = [(Tool::Select, Ic::Select, "Select & move (V)", ""), (Tool::Text, Ic::Text, "Text (T)", "Text"), (Tool::Draw, Ic::Draw, "Draw (D)", "Draw"), (Tool::Highlight, Ic::Highlight, "Highlight (H)", "Highlight"), (Tool::Redact, Ic::Redact, "Redact (R): permanently removes what's underneath when you export", "Redact")];
                    let mut rects = vec![];
                    let start = ui.cursor().min;
                    let ind = ui.painter().add(Shape::Noop);
                    for (tool, ic, tip, label) in tools {
                        // web: 32px tall, 10px padding, icon + 6px + label; muted, ink on hover,
                        // accent (medium weight) when chosen
                        let on = self.tool == tool;
                        let font = if on { FontId::new(13.0, FontFamily::Name("medium".into())) } else { FontId::proportional(13.0) };
                        let g = (!label.is_empty()).then(|| ui.painter().layout_no_wrap(label.to_string(), font, pal.ink));
                        let w = 20.0 + 16.0 + g.as_ref().map(|g| g.size().x + 6.0).unwrap_or(0.0);
                        let (r, resp) = ui.allocate_exact_size(vec2(w, 32.0), Sense::click());
                        let h = theme::anim(ctx, resp.id.with("h"), if resp.hovered() { 1.0 } else { 0.0 }, 0.15, theme::ease_out);
                        let isc = theme::anim(ctx, resp.id.with("i"), if resp.hovered() { 1.08 } else { 1.0 }, 0.25, theme::spring);
                        let c = if on { pal.acc } else { theme::lerp_c(pal.mute, pal.ink, h) };
                        theme::icon_t(ui.painter(), Rect::from_center_size(pos2(r.min.x + 10.0 + 8.0, r.center().y), vec2(16.0, 16.0)), ic, c, isc, 0.0);
                        if let Some(g) = g {
                            ui.painter().galley(pos2(r.min.x + 10.0 + 16.0 + 6.0, r.center().y - g.size().y / 2.0), g, c);
                        }
                        if resp.tip(tip).clicked() {
                            self.set_tool(ctx, tool);
                        }
                        rects.push((tool, r));
                    }
                    if let Some((_, r)) = rects.iter().find(|(t, _)| *t == self.tool) {
                        let x = theme::anim(ctx, Id::new("ind_x"), r.min.x - start.x, 0.3, theme::spring);
                        let w = theme::anim(ctx, Id::new("ind_w"), r.width(), 0.3, theme::spring);
                        ui.painter().set(ind, Shape::rect_filled(Rect::from_min_size(pos2(start.x + x, r.min.y), vec2(w, r.height())), 9.0, pal.acc_soft));
                    }
                    ui.add_space(4.0);
                    let (sep, _) = ui.allocate_exact_size(vec2(1.0, 18.0), Sense::hover());
                    ui.painter().rect_filled(sep, 0.0, pal.line2);
                    ui.add_space(8.0);
                    for c in COLORS {
                        // 18px swatches that grow on hover; the chosen one gets an accent ring
                        let (r, resp) = ui.allocate_exact_size(vec2(23.0, 32.0), Sense::click());
                        let s = theme::anim(ctx, resp.id.with("h"), if resp.hovered() { 1.15 } else { 1.0 }, 0.2, theme::spring);
                        let rad = 9.0 * s;
                        let chosen = theme::anim(ctx, resp.id.with("on"), if self.color == c { 1.0 } else { 0.0 }, 0.2, theme::ease_out);
                        if chosen > 0.0 {
                            ui.painter().circle_stroke(r.center(), rad + 2.0 + 0.75, Stroke::new(1.5, pal.acc.gamma_multiply(chosen)));
                        }
                        ui.painter().circle_filled(r.center(), rad, c32(c));
                        ui.painter().circle_stroke(r.center(), rad - 0.5, Stroke::new(1.0, pal.line2));
                        if resp.clicked() {
                            self.color = c;
                            self.apply_style(Some(c), None);
                        }
                    }
                    ui.add_space(4.0);
                    // size stepper: − 14 +
                    ui.allocate_ui_with_layout(vec2(80.0, 30.0), Layout::left_to_right(Align::Center), |ui| {
                        Frame::NONE.stroke(Stroke::new(1.0, pal.line2)).corner_radius(8).show(ui, |ui| {
                            ui.spacing_mut().item_spacing.x = 0.0;
                            let step = |ui: &mut Ui, sym: &str, tip: &str| -> bool {
                                let (r, resp) = ui.allocate_exact_size(vec2(24.0, 28.0), Sense::click());
                                let h = theme::anim(ui.ctx(), resp.id.with("h"), if resp.hovered() { 1.0 } else { 0.0 }, 0.15, theme::ease_out);
                                let press = if resp.is_pointer_button_down_on() { 0.96 } else { 1.0 };
                                ui.painter().rect_filled(Rect::from_center_size(r.center(), r.size() * press), 7.0, theme::lerp_c(Color32::TRANSPARENT, pal.hover, h));
                                ui.painter().text(r.center(), Align2::CENTER_CENTER, sym, FontId::proportional(14.0), pal.ink);
                                resp.tip(tip).clicked()
                            };
                            if step(ui, "−", "Smaller") {
                                self.size = (self.size - if self.size > 24.0 { 4.0 } else { 1.0 }).max(4.0);
                                self.apply_style(None, Some(self.size));
                            }
                            let (r, _) = ui.allocate_exact_size(vec2(30.0, 28.0), Sense::hover());
                            ui.painter().text(r.center(), Align2::CENTER_CENTER, format!("{:.0}", self.size), FontId::proportional(13.0), pal.ink);
                            if step(ui, "+", "Bigger") {
                                self.size = (self.size + if self.size >= 24.0 { 4.0 } else { 1.0 }).min(144.0);
                                self.apply_style(None, Some(self.size));
                            }
                        });
                    });
                    ui.add_space(4.0);
                    let (sep, _) = ui.allocate_exact_size(vec2(1.0, 18.0), Sense::hover());
                    ui.painter().rect_filled(sep, 0.0, pal.line2);
                    ui.add_space(4.0);
                    if ibtn(ui, pal, Ic::Undo, "Undo (Ctrl Z)", !self.undo.is_empty(), false).clicked() {
                        self.restore(false);
                    }
                    if ibtn(ui, pal, Ic::Redo, "Redo (Ctrl Y)", !self.redo.is_empty(), false).clicked() {
                        self.restore(true);
                    }
                    ui.add_space(2.0);
                    let (dr, dresp) = ui.allocate_exact_size(vec2(56.0, 32.0), Sense::click());
                    let dh = theme::anim(ctx, dresp.id.with("h"), if dresp.hovered() { 1.0 } else { 0.0 }, 0.15, theme::ease_out);
                    let dp = if dresp.is_pointer_button_down_on() { 0.96 } else { 1.0 };
                    ui.painter().rect_filled(Rect::from_center_size(dr.center(), dr.size() * dp), 8.0, theme::lerp_c(Color32::TRANSPARENT, pal.hover, dh));
                    ui.painter().text(dr.center(), Align2::CENTER_CENTER, "Done", FontId::new(13.0 * dp, FontFamily::Name("medium".into())), pal.acc);
                    if dresp.tip("Done (E)").clicked() {
                        self.set_edit(ctx, false);
                    }
                });
            });
        });
    }

    // ------------------------------------------------------------ find

    fn find_bar(&mut self, ctx: &Context, pal: &Pal) {
        let on = self.find.open && !self.pages.is_empty();
        let mv = theme::anim(ctx, Id::new("find_move"), if on { 1.0 } else { 0.0 }, 0.25, theme::spring);
        let t = theme::anim(ctx, Id::new("find_fade"), if on { 1.0 } else { 0.0 }, 0.18, |x| x);
        if t <= 0.001 {
            return;
        }
        let now = ctx.input(|i| i.time);
        // a little shake when Enter finds nothing
        let st = ((now - self.find.shake) / 0.35) as f32;
        let shake = if (0.0..1.0).contains(&st) {
            ctx.request_repaint();
            let keys = [(0.0, 0.0), (0.25, -5.0), (0.5, 4.0), (0.75, -2.0), (1.0, 0.0)];
            let k = keys.windows(2).find(|w| st >= w[0].0 && st <= w[1].0).unwrap();
            let f = (st - k[0].0) / (k[1].0 - k[0].0);
            k[0].1 + (k[1].1 - k[0].1) * f
        } else {
            0.0
        };
        let pivot = pos2(self.view.max.x - 14.0 + shake, self.view.min.y + 10.0);
        spring_layer(ctx, LayerId::new(Order::Foreground, Id::new("find")), pivot, mv, -8.0, 0.98);
        Area::new(Id::new("find")).order(Order::Foreground).fixed_pos(pivot).pivot(Align2::RIGHT_TOP).show(ctx, |ui| {
            ui.multiply_opacity(t);
            Frame::NONE.fill(pal.raise).stroke(Stroke::new(1.0, pal.line)).corner_radius(12).inner_margin(Margin::same(6)).shadow(ui.visuals().popup_shadow).show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 2.0;
                    let r = Frame::NONE.fill(pal.hover).corner_radius(8).inner_margin(Margin::symmetric(8, 6)).show(ui, |ui| {
                        ui.add(TextEdit::singleline(&mut self.find.q).hint_text("Find in document").desired_width(210.0).frame(false).id(Id::new("find_q")))
                    }).inner;
                    if self.find.focus {
                        r.request_focus();
                        self.find.focus = false;
                    }
                    if r.changed() {
                        self.find.changed = now;
                    }
                    if r.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)) {
                        let back = ui.input(|i| i.modifiers.shift);
                        if self.find.searched != self.find.q {
                            self.run_search();
                        } else {
                            self.step_find(if back { -1 } else { 1 });
                        }
                        let (have, total) = self.index_done();
                        if self.find.hits.is_empty() && have >= total && !self.find.q.trim().is_empty() {
                            self.find.shake = now;
                        }
                        r.request_focus();
                    }
                    let (have, total) = self.index_done();
                    if have < total {
                        ctx.request_repaint_after(std::time::Duration::from_millis(150));
                    }
                    let stat = if self.find.q.trim().is_empty() {
                        String::new()
                    } else if self.find.hits.is_empty() {
                        if have < total { format!("Indexing {}%", have * 100 / total.max(1)) } else { "No results".into() }
                    } else {
                        format!("{} of {}{}", self.find.cur + 1, self.find.hits.len(), if have < total { "+" } else { "" })
                    };
                    ui.add_sized(vec2(86.0, 32.0), Label::new(RichText::new(stat).size(12.0).color(pal.mute)));
                    if ibtn(ui, pal, Ic::Up, "Previous (Shift+Enter)", !self.find.hits.is_empty(), false).clicked() {
                        self.step_find(-1);
                    }
                    if ibtn(ui, pal, Ic::Down, "Next (Enter)", !self.find.hits.is_empty(), false).clicked() {
                        self.step_find(1);
                    }
                    if ibtn(ui, pal, Ic::Close, "Close (Esc)", true, false).clicked() {
                        self.find.open = false;
                        self.find.rects = None;
                    }
                });
            });
        });
        if self.find.q != self.find.searched && now - self.find.changed > 0.12 {
            self.run_search();
        } else if self.find.stale && now - self.find.changed > 0.3 {
            self.find.changed = now;
            self.run_search();
        }
        if self.find.q != self.find.searched || self.find.stale {
            ctx.request_repaint_after(std::time::Duration::from_millis(130));
        }
    }

    // ------------------------------------------------------------ overlays

    fn overlays(&mut self, ctx: &Context, pal: &Pal) {
        let now = ctx.input(|i| i.time);
        // toast
        if let Some((msg, t0)) = self.toast.clone() {
            let t0 = if t0 == 0.0 {
                self.toast = Some((msg.clone(), now));
                now
            } else {
                t0
            };
            let age = (now - t0) as f32;
            let life = 2.6 + msg.len() as f32 * 0.02;
            if age > life + 0.3 {
                self.toast = None;
            } else {
                let a = (age / 0.2).min(1.0).min(((life + 0.3 - age) / 0.3).max(0.0));
                let mv = if age < life { theme::spring((age / 0.35).min(1.0)) } else { 1.0 };
                let pivot = pos2(self.view.center().x, self.view.max.y - 24.0);
                spring_layer(ctx, LayerId::new(Order::Tooltip, Id::new("toast")), pivot, mv, 16.0, 0.96);
                Area::new(Id::new("toast")).order(Order::Tooltip).fixed_pos(pivot).pivot(Align2::CENTER_BOTTOM).interactable(false).show(ctx, |ui| {
                    ui.multiply_opacity(a);
                    Frame::NONE.fill(pal.ink).corner_radius(10).inner_margin(Margin::symmetric(16, 10)).shadow(ui.visuals().popup_shadow).show(ui, |ui| {
                        ui.add(Label::new(RichText::new(&msg).color(pal.bg).font(FontId::new(13.0, FontFamily::Name("medium".into())))).wrap_mode(TextWrapMode::Extend));
                    });
                });
                // animate in and out; stay still (no redraws) in between
                if age < 0.4 || age > life {
                    ctx.request_repaint();
                } else {
                    ctx.request_repaint_after(std::time::Duration::from_secs_f32(life - age));
                }
            }
        }
        // busy
        if self.busy.is_none() {
            theme::anim_reset(ctx, Id::new("busy_in"));
        }
        if let Some((label, f)) = self.busy.clone() {
            let now = ctx.input(|i| i.time);
            let mv = theme::anim_from(ctx, Id::new("busy_in"), 0.0, 1.0, 0.3, theme::spring);
            let pivot = pos2(self.view.center().x, self.view.min.y + 12.0);
            spring_layer(ctx, LayerId::new(Order::Tooltip, Id::new("busy")), pivot, mv, -10.0, 1.0);
            let shown_f = theme::anim(ctx, Id::new("busy_f"), f.max(0.0), 0.3, theme::ease_out);
            Area::new(Id::new("busy")).order(Order::Tooltip).fixed_pos(pivot).pivot(Align2::CENTER_TOP).interactable(false).show(ctx, |ui| {
                ui.multiply_opacity(mv.min(1.0));
                Frame::NONE.fill(pal.raise).stroke(Stroke::new(1.0, pal.line2)).corner_radius(12).inner_margin(Margin::symmetric(16, 12)).shadow(egui::epaint::Shadow { offset: [0, 8], blur: 24, spread: 0, color: Color32::from_black_alpha(if pal.dark { 110 } else { 35 }) }).show(ui, |ui| {
                    ui.set_min_width(208.0);
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 12.0;
                        // spinner: a faint ring with an accent arc turning every 0.7s
                        let (sr, _) = ui.allocate_exact_size(vec2(14.0, 14.0), Sense::hover());
                        ui.painter().circle_stroke(sr.center(), 6.0, Stroke::new(2.0, pal.line2));
                        let a0 = (now % 0.7 / 0.7) as f32 * std::f32::consts::TAU;
                        let arc: Vec<Pos2> = (0..=12).map(|k| { let a = a0 + k as f32 / 12.0 * 1.6; sr.center() + vec2(a.cos(), a.sin()) * 6.0 }).collect();
                        ui.painter().add(Shape::line(arc, Stroke::new(2.0, pal.acc)));
                        ui.add(Label::new(RichText::new(label).font(FontId::new(13.0, FontFamily::Name("medium".into()))).color(pal.ink)).wrap_mode(TextWrapMode::Extend));
                        if f >= 0.0 {
                            let (br, _) = ui.allocate_exact_size(vec2(96.0, 4.0), Sense::hover());
                            ui.painter().rect_filled(br, 2.0, pal.line2);
                            ui.painter().rect_filled(Rect::from_min_size(br.min, vec2(br.width() * shown_f.clamp(0.0, 1.0), 4.0)), 2.0, pal.acc);
                        }
                    });
                });
            });
            ctx.request_repaint();
        }
        // dropping files
        if ctx.input(|i| !i.raw.hovered_files.is_empty()) && !self.pages.is_empty() {
            let p = ctx.layer_painter(LayerId::new(Order::Foreground, Id::new("drop")));
            p.rect_stroke(self.view.shrink(6.0), 12.0, Stroke::new(2.0, pal.acc), StrokeKind::Inside);
            p.text(self.view.center(), Align2::CENTER_CENTER, if self.sidebar { "Drop to open · drop on the sidebar to add pages" } else { "Drop to open" }, FontId::new(16.0, FontFamily::Name("medium".into())), pal.acc);
        }
        // updating: a small pill in the bottom-right corner, out of the way
        let pill_on = self.upd_pill.is_some();
        let pt = theme::anim(ctx, Id::new("upd_pill_move"), if pill_on { 1.0 } else { 0.0 }, 0.4, theme::spring);
        let pf = theme::anim(ctx, Id::new("upd_pill_fade"), if pill_on { 1.0 } else { 0.0 }, 0.2, |x| x);
        if let Some((label, f)) = self.upd_pill.clone().or_else(|| (pf > 0.001).then(|| ("Updating Previ".to_string(), 1.0))) {
            let now = ctx.input(|i| i.time);
            let pivot = pos2(self.view.max.x - 16.0, self.view.max.y - 16.0);
            spring_layer(ctx, LayerId::new(Order::Tooltip, Id::new("upd_pill")), pivot, pt, 14.0, 0.96);
            let shown = theme::anim(ctx, Id::new("upd_pill_f"), f, 0.3, theme::ease_out);
            Area::new(Id::new("upd_pill")).order(Order::Tooltip).fixed_pos(pivot).pivot(Align2::RIGHT_BOTTOM).interactable(false).show(ctx, |ui| {
                ui.multiply_opacity(pf);
                Frame::NONE.fill(pal.raise).stroke(Stroke::new(1.0, pal.line2)).corner_radius(12).inner_margin(Margin::symmetric(14, 10)).shadow(egui::epaint::Shadow { offset: [0, 8], blur: 24, spread: 0, color: Color32::from_black_alpha(if pal.dark { 110 } else { 35 }) }).show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 10.0;
                        let (sr, _) = ui.allocate_exact_size(vec2(14.0, 14.0), Sense::hover());
                        ui.painter().circle_stroke(sr.center(), 6.0, Stroke::new(2.0, pal.line2));
                        let a0 = (now % 0.7 / 0.7) as f32 * std::f32::consts::TAU;
                        let arc: Vec<Pos2> = (0..=12).map(|k| { let a = a0 + k as f32 / 12.0 * 1.6; sr.center() + vec2(a.cos(), a.sin()) * 6.0 }).collect();
                        ui.painter().add(Shape::line(arc, Stroke::new(2.0, pal.acc)));
                        ui.add(Label::new(RichText::new(&label).font(FontId::new(12.5, FontFamily::Name("medium".into()))).color(pal.ink)).wrap_mode(TextWrapMode::Extend));
                        let (br, _) = ui.allocate_exact_size(vec2(72.0, 4.0), Sense::hover());
                        ui.painter().rect_filled(br, 2.0, pal.line2);
                        ui.painter().rect_filled(Rect::from_min_size(br.min, vec2(br.width() * shown.clamp(0.0, 1.0), 4.0)), 2.0, pal.acc);
                    });
                });
            });
            ctx.request_repaint();
        }
        // update ready (web: "Version X is ready", slides up from the corner)
        let upd_on = self.update.is_some();
        let ut = theme::anim(ctx, Id::new("upd_move"), if upd_on { 1.0 } else { 0.0 }, 0.35, theme::spring);
        let uf = theme::anim(ctx, Id::new("upd_fade"), if upd_on { 1.0 } else { 0.0 }, 0.2, |x| x);
        if let Some(v) = self.update.clone().filter(|_| uf > 0.001) {
            let pivot = pos2(self.view.min.x + 16.0, self.view.max.y - 16.0);
            spring_layer(ctx, LayerId::new(Order::Foreground, Id::new("upd")), pivot, ut, 12.0, 1.0);
            Area::new(Id::new("upd")).order(Order::Foreground).fixed_pos(pivot).pivot(Align2::LEFT_BOTTOM).show(ctx, |ui| {
                ui.multiply_opacity(uf);
                Frame::NONE.fill(pal.raise).stroke(Stroke::new(1.0, pal.line2)).corner_radius(12).inner_margin(Margin { left: 14, right: 8, top: 8, bottom: 8 }).shadow(egui::epaint::Shadow { offset: [0, 8], blur: 24, spread: 0, color: Color32::from_black_alpha(if pal.dark { 110 } else { 35 }) }).show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 10.0;
                        ui.label(RichText::new(format!("Version {v} is ready")).font(FontId::new(13.0, FontFamily::Name("medium".into()))).color(pal.ink));
                        ui.spacing_mut().item_spacing.x = 6.0;
                        if pill_button(ui, pal, "Later", false, true).clicked() {
                            self.update = None;
                        }
                        if pill_button(ui, pal, "Restart & update", true, true).clicked() {
                            if self.dirty() {
                                self.toast(ctx, "Export your changes first, or Previ updates next time you open it");
                            } else {
                                self.upd_pill = Some(("Restarting".into(), 1.0));
                                self.upd_restart_at = Some(ctx.input(|i| i.time) + 0.25);
                                self.update = None;
                            }
                        }
                    });
                });
            });
        }
    }

    // ------------------------------------------------------------ export

    fn open_export(&mut self) {
        if self.pages.is_empty() {
            return;
        }
        self.commit_text();
        let pages = if self.sel.len() > 1 { PagesSel::Selected } else { PagesSel::All };
        self.export_seq += 1;
        self.export = Some(ExportDlg { pages, custom: String::new(), split: Split::One, every: "10".into(), fmt: Fmt::Pdf, dpi: 150.0, focus_custom: false });
    }
    fn open_export_sel(&mut self) {
        self.open_export();
        if let Some(d) = &mut self.export {
            if !self.sel.is_empty() {
                d.pages = PagesSel::Selected;
            }
        }
    }
    fn parse_ranges(s: &str, n: usize) -> (Vec<(String, Vec<usize>)>, bool) {
        let mut out = vec![];
        let mut bad = false;
        for part in s.split([',', ';']).map(|p| p.trim()).filter(|p| !p.is_empty()) {
            let (a, b) = if let Some((a, b)) = part.split_once(['-', '–']) {
                let a = a.trim();
                let b = b.trim();
                (if a.is_empty() { Some(1) } else { a.parse().ok() }, if b.is_empty() { Some(n) } else { b.parse().ok() })
            } else {
                let v = part.parse().ok();
                (v, v)
            };
            match (a, b) {
                (Some(a), Some(b)) if a >= 1 && b <= n && a <= b => {
                    out.push((if a == b { format!("p{a}") } else { format!("p{a}-{b}") }, (a - 1..b).collect()));
                }
                _ => bad = true,
            }
        }
        (out, bad)
    }
    fn chapters(&self) -> Vec<(String, usize, usize)> {
        let mut starts: Vec<(usize, String)> = vec![];
        for (i, pg) in self.pages.iter().enumerate() {
            if let Some((s, p)) = pg.src {
                if let Some((t, _)) = self.sources.get(&s).and_then(|m| m.chapters.iter().find(|(_, cp)| *cp == p)) {
                    if !starts.iter().any(|(k, _)| *k == i) {
                        starts.push((i, t.clone()));
                    }
                }
            }
        }
        starts.sort_by_key(|x| x.0);
        let mut out = vec![];
        if let Some((f, _)) = starts.first() {
            if *f > 0 {
                out.push(("Front matter".into(), 0, f - 1));
            }
        }
        for (k, (i, t)) in starts.iter().enumerate() {
            let end = starts.get(k + 1).map(|x| x.0).unwrap_or(self.pages.len()) - 1;
            out.push((t.clone(), *i, end));
        }
        out
    }
    /// Returns (groups of page indices with labels, total pages, bad range)
    fn plan(&self, d: &ExportDlg) -> (Vec<(String, Vec<usize>)>, usize, bool) {
        let n = self.pages.len();
        let (base, ranges, bad): (Vec<usize>, Vec<(String, Vec<usize>)>, bool) = match d.pages {
            PagesSel::All => ((0..n).collect(), vec![], false),
            PagesSel::Selected => (self.pages.iter().enumerate().filter(|(_, p)| self.sel.contains(&p.id)).map(|(i, _)| i).collect(), vec![], false),
            PagesSel::Custom => {
                let (r, bad) = Self::parse_ranges(&d.custom, n);
                (r.iter().flat_map(|(_, v)| v.clone()).collect(), r, bad)
            }
        };
        let label = |g: &[usize]| if g.len() > 1 { format!("p{}-{}", g[0] + 1, g[g.len() - 1] + 1) } else { format!("p{}", g[0] + 1) };
        let groups: Vec<(String, Vec<usize>)> = if d.fmt != Fmt::Pdf {
            vec![(String::new(), base.clone())]
        } else {
            match d.split {
                Split::One => vec![(String::new(), base.clone())],
                Split::Ranges if d.pages == PagesSel::Custom => ranges,
                Split::Ranges => {
                    let mut g: Vec<Vec<usize>> = vec![];
                    for i in &base {
                        match g.last_mut() {
                            Some(l) if *l.last().unwrap() + 1 == *i => l.push(*i),
                            _ => g.push(vec![*i]),
                        }
                    }
                    g.into_iter().map(|v| (label(&v), v)).collect()
                }
                Split::Every => {
                    let k: usize = d.every.trim().parse().unwrap_or(1).max(1);
                    base.chunks(k).map(|c| (label(c), c.to_vec())).collect()
                }
                Split::Single => base.iter().map(|i| (format!("p{}", i + 1), vec![*i])).collect(),
                Split::Chapters => {
                    let set: HashSet<usize> = base.iter().copied().collect();
                    self.chapters().into_iter().enumerate().map(|(k, (t, a, b))| (format!("{:02} {t}", k + 1), (a..=b).filter(|i| set.contains(i)).collect())).collect()
                }
            }
        };
        let groups: Vec<_> = groups.into_iter().filter(|(_, v)| !v.is_empty()).collect();
        (groups, base.len(), bad)
    }

    fn export_dialog(&mut self, ctx: &Context, pal: &Pal) {
        // a fresh id per opening, so the dialog never starts at a size left over from last time
        let did = Id::new(("export", self.export_seq));
        let Some(mut d) = self.export.take() else {
            dialog_closed(ctx, did);
            return;
        };
        let mut go = false;
        let mut close = false;
        let has_ch = !self.chapters().is_empty();
        if !has_ch && d.split == Split::Chapters {
            d.split = Split::One;
        }
        dialog_motion(ctx, did);
        let m = Modal::new(did).backdrop_color(Color32::TRANSPARENT).frame(Frame::NONE.fill(pal.raise).stroke(Stroke::new(1.0, pal.line)).corner_radius(16).inner_margin(Margin::same(20)).shadow(ctx.style().visuals.window_shadow)).show(ctx, |ui| {
            ui.set_width(460.0);
            ui.horizontal(|ui| {
                ui.label(RichText::new("Export").font(FontId::new(17.0, FontFamily::Name("medium".into()))));
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if ibtn(ui, pal, Ic::Close, "", true, false).clicked() {
                        close = true;
                    }
                });
            });
            ui.add_space(8.0);
            let section = |ui: &mut Ui, t: &str| {
                ui.add_space(8.0);
                ui.label(RichText::new(t).font(FontId::new(12.0, FontFamily::Name("medium".into()))).color(pal.mute));
                ui.add_space(2.0);
            };
            section(ui, "Pages");
            let sl = if self.sel.is_empty() { "Selected".to_string() } else { format!("Selected ({})", self.sel.len()) };
            let sel_i = match d.pages { PagesSel::All => 0, PagesSel::Selected => 1, PagesSel::Custom => 2 };
            if let Some(k) = chip_group(ui, pal, did.with("g_pages"), &[("All".into(), true), (sl, !self.sel.is_empty()), ("Custom range".into(), true)], sel_i) {
                d.pages = [PagesSel::All, PagesSel::Selected, PagesSel::Custom][k];
                if k == 2 {
                    d.focus_custom = true;
                }
            }
            let custom_on = d.pages == PagesSel::Custom;
            reveal(ui, did.with("r_custom"), custom_on, 46.0, |ui| {
                ui.add_space(8.0);
                let (r, bad) = Self::parse_ranges(&d.custom, self.pages.len());
                ui.horizontal(|ui| {
                    let te = Frame::NONE.fill(pal.bg).stroke(Stroke::new(1.0, if bad { pal.danger } else { pal.line2 })).corner_radius(9).inner_margin(Margin::symmetric(10, 8)).show(ui, |ui| {
                        ui.add(TextEdit::singleline(&mut d.custom).hint_text("e.g. 1-3, 7, 10-").desired_width(300.0).frame(false))
                    });
                    let foc = theme::anim(ui.ctx(), did.with("f_custom"), if te.inner.has_focus() { 1.0 } else { 0.0 }, 0.15, theme::ease_out);
                    if foc > 0.01 && !bad {
                        ui.painter().rect_stroke(te.response.rect.expand(1.5), 10.5, Stroke::new(3.0, pal.acc_soft.gamma_multiply(foc)), StrokeKind::Outside);
                        ui.painter().rect_stroke(te.response.rect, 9.0, Stroke::new(1.0, pal.acc.gamma_multiply(foc)), StrokeKind::Inside);
                    }
                    if d.focus_custom && custom_on {
                        te.inner.request_focus();
                        d.focus_custom = false;
                    }
                    let n: usize = r.iter().map(|x| x.1.len()).sum();
                    ui.label(RichText::new(if bad { "Check the range".to_string() } else { format!("{n} page{}", if n == 1 { "" } else { "s" }) }).size(12.0).color(if bad { pal.danger } else { pal.faint }));
                });
            });
            let pdf_t = theme::anim(ctx, did.with("pdf_t"), if d.fmt == Fmt::Pdf { 1.0 } else { 0.0 }, 0.28, theme::ease_out);
            reveal(ui, did.with("r_split"), d.fmt == Fmt::Pdf, 128.0, |ui| {
                section(ui, "Split into");
                let splits = [(Split::One, "One file", true), (Split::Ranges, "File per range", true), (Split::Every, "Every N pages", true), (Split::Chapters, "File per chapter", has_ch), (Split::Single, "File per page", true)];
                let cur = splits.iter().position(|s| s.0 == d.split).unwrap_or(0);
                if let Some(k) = chip_group(ui, pal, did.with("g_split"), &splits.iter().map(|s| (s.1.to_string(), s.2)).collect::<Vec<_>>(), cur) {
                    d.split = splits[k].0;
                }
                let hint = match d.split {
                    Split::One => "Everything goes into a single PDF.",
                    Split::Ranges if d.pages == PagesSel::Custom => "Each range you type becomes its own PDF: \"1-3, 7-9\" gives two files.",
                    Split::Ranges => "Each unbroken run of pages becomes its own PDF.",
                    Split::Every => "Splits into equal chunks of pages.",
                    Split::Chapters => "Uses the PDF's bookmarks: one file per top-level chapter.",
                    Split::Single => "Every page becomes its own PDF.",
                };
                ui.add_space(2.0);
                ui.label(RichText::new(hint).size(12.0).color(pal.faint));
            });
            let _ = pdf_t;
            reveal(ui, did.with("r_every"), d.fmt == Fmt::Pdf && d.split == Split::Every, 42.0, |ui| {
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    ui.label(RichText::new("Pages per file").size(12.0).color(pal.mute));
                    Frame::NONE.fill(pal.bg).stroke(Stroke::new(1.0, pal.line2)).corner_radius(9).inner_margin(Margin::symmetric(10, 6)).show(ui, |ui| {
                        ui.add(TextEdit::singleline(&mut d.every).desired_width(48.0).frame(false));
                    });
                });
            });
            section(ui, "Format");
            let fmts = [(Fmt::Pdf, "PDF"), (Fmt::Png, "PNG images"), (Fmt::Jpg, "JPG images")];
            let cur = fmts.iter().position(|f| f.0 == d.fmt).unwrap_or(0);
            if let Some(k) = chip_group(ui, pal, did.with("g_fmt"), &fmts.iter().map(|f| (f.1.to_string(), true)).collect::<Vec<_>>(), cur) {
                d.fmt = fmts[k].0;
            }
            reveal(ui, did.with("r_dpi"), d.fmt != Fmt::Pdf, 44.0, |ui| {
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    ui.label(RichText::new("Resolution").size(12.0).color(pal.mute));
                    ui.add_space(4.0);
                    let dpis = [(96.0, "Screen"), (150.0, "150 dpi"), (300.0, "300 dpi")];
                    let cur = dpis.iter().position(|v| v.0 == d.dpi).unwrap_or(1);
                    if let Some(k) = chip_group(ui, pal, did.with("g_dpi"), &dpis.iter().map(|v| (v.1.to_string(), true)).collect::<Vec<_>>(), cur) {
                        d.dpi = dpis[k].0;
                    }
                });
            });
            let (groups, n, bad) = self.plan(&d);
            let files = if d.fmt == Fmt::Pdf { groups.len() } else { n };
            let redacted = groups.iter().flat_map(|g| g.1.iter()).any(|i| self.pages[*i].redacted());
            ui.add_space(10.0);
            Frame::NONE.fill(pal.hover).corner_radius(10).inner_margin(Margin::symmetric(14, 10)).show(ui, |ui| {
                ui.set_width(ui.available_width());
                let what = match (d.fmt, files) {
                    (_, 0) => "Nothing to export yet.".to_string(),
                    (Fmt::Pdf, 1) => format!("1 PDF · {n} page{}", if n == 1 { "" } else { "s" }),
                    (Fmt::Pdf, f) => format!("{f} PDFs into a folder you pick · {n} pages"),
                    (_, 1) => "1 image".to_string(),
                    (_, f) => format!("{f} images into a folder you pick"),
                };
                ui.label(RichText::new(what).color(pal.ink));
                if redacted {
                    ui.label(RichText::new("Pages with redactions are flattened, so the hidden content is gone for good.").size(12.0).color(pal.mute));
                }
            });
            ui.add_space(16.0);
            // just the button row's height (filling the dialog left a gap above the buttons)
            ui.allocate_ui_with_layout(vec2(ui.available_width(), 36.0), Layout::right_to_left(Align::Center), |ui| {
                ui.spacing_mut().item_spacing.x = 8.0;
                let enter = ui.input(|i| i.key_pressed(Key::Enter));
                if pill_button(ui, pal, "Export", true, files > 0 && !bad).clicked() || (enter && files > 0 && !bad) {
                    go = true;
                }
                if pill_button(ui, pal, "Cancel", false, true).clicked() {
                    close = true;
                }
            });
        });
        if m.should_close() {
            close = true;
        }
        if go {
            self.start_export(ctx, &d);
            close = true;
        }
        if !close {
            self.export = Some(d);
        }
    }

    fn start_export(&mut self, ctx: &Context, d: &ExportDlg) {
        let (groups, _, _) = self.plan(d);
        let stem = sanitize(&self.name);
        let (ext, format) = match d.fmt {
            Fmt::Pdf => ("pdf", ExportFormat::Pdf),
            Fmt::Png => ("png", ExportFormat::Png(d.dpi)),
            Fmt::Jpg => ("jpg", ExportFormat::Jpg(d.dpi)),
        };
        // one output file per entry
        let items: Vec<(String, Vec<Page>)> = if d.fmt == Fmt::Pdf {
            groups.iter().map(|(l, v)| (if l.is_empty() { format!("{stem}.{ext}") } else { format!("{stem} - {}.{ext}", sanitize(l)) }, v.iter().map(|i| self.pages[*i].clone()).collect())).collect()
        } else {
            let w = self.pages.len().to_string().len();
            groups[0].1.iter().map(|i| (format!("{stem} - p{:0w$}.{ext}", i + 1), vec![self.pages[*i].clone()])).collect()
        };
        if items.is_empty() {
            return;
        }
        let test_dir = if cfg!(debug_assertions) { std::env::var_os("PREVI_TEST_OUT").map(PathBuf::from) } else { None };
        let files: Vec<(PathBuf, Vec<Page>)> = if let Some(dir) = test_dir {
            items.into_iter().map(|(n, p)| (dir.join(n), p)).collect()
        } else if items.len() == 1 {
            let Some(p) = rfd::FileDialog::new().set_file_name(&items[0].0).add_filter(ext.to_uppercase(), &[ext]).save_file() else { return };
            vec![(p, items.into_iter().next().unwrap().1)]
        } else {
            let Some(dir) = rfd::FileDialog::new().set_title("Choose a folder for the exported files").pick_folder() else { return };
            items.into_iter().map(|(n, p)| (dir.join(n), p)).collect()
        };
        self.export_id += 1;
        self.busy = Some(("Exporting".into(), 0.0));
        self.eng.send(Req::Export { id: self.export_id, files, format });
        let _ = ctx;
    }

    fn quick_save(&mut self) {
        if self.pages.is_empty() {
            return;
        }
        self.commit_text();
        let name = format!("{}.pdf", sanitize(&self.name));
        if let Some(p) = rfd::FileDialog::new().set_file_name(&name).add_filter("PDF", &["pdf"]).save_file() {
            self.export_id += 1;
            self.busy = Some(("Saving".into(), 0.0));
            self.eng.send(Req::Export { id: self.export_id, files: vec![(p, self.pages.clone())], format: ExportFormat::Pdf });
        }
    }

    /// "Make Previ your PDF app?" — shown shortly after launch when Previ isn't the default
    /// PDF app, unless the user ticked "Don't ask again".
    fn default_prompt(&mut self, ctx: &Context, pal: &Pal) {
        let now = ctx.input(|i| i.time);
        if self.ask_default == AskDefault::Pending {
            if self.start_t >= 0.0 && now - self.start_t > 1.2 && self.confirm.is_none() && self.export.is_none() && self.busy.is_none() {
                self.ask_default = AskDefault::Open;
            } else {
                ctx.request_repaint_after(std::time::Duration::from_millis(300));
                return;
            }
        }
        if self.ask_default != AskDefault::Open {
            return;
        }
        let id = Id::new("ask_default");
        dialog_motion(ctx, id);
        let mut answer: Option<bool> = None;
        let m = Modal::new(id).backdrop_color(Color32::TRANSPARENT).frame(Frame::NONE.fill(pal.raise).stroke(Stroke::new(1.0, pal.line2)).corner_radius(16).inner_margin(Margin::same(20)).shadow(egui::epaint::Shadow { offset: [0, 12], blur: 32, spread: 0, color: Color32::from_black_alpha(if pal.dark { 150 } else { 45 }) })).show(ctx, |ui| {
            ui.set_width(420.0);
            ui.horizontal(|ui| {
                let (lr, _) = ui.allocate_exact_size(vec2(44.0, 44.0), Sense::hover());
                ui.painter().rect_filled(lr, 12.0, pal.acc_soft);
                theme::logo(ui.painter(), lr.center(), 34.0, pal.acc);
                ui.add_space(6.0);
                ui.vertical(|ui| {
                    ui.add_space(2.0);
                    ui.label(RichText::new("Make Previ your PDF app?").font(FontId::new(15.0, FontFamily::Name("medium".into()))).color(pal.ink));
                    ui.add_space(2.0);
                    ui.label(RichText::new("Open PDFs in Previ whenever you double-click them.").size(13.0).color(pal.mute));
                });
            });
            ui.add_space(18.0);
            ui.horizontal(|ui| {
                // "Don't ask again" checkbox
                let (r, resp) = ui.allocate_exact_size(vec2(130.0, 34.0), Sense::click());
                if resp.clicked() {
                    self.ask_never = !self.ask_never;
                }
                let t = theme::anim(ctx, id.with("chk"), if self.ask_never { 1.0 } else { 0.0 }, 0.2, theme::ease_out);
                let pop = theme::anim(ctx, id.with("chk_pop"), if self.ask_never { 1.0 } else { 0.0 }, 0.3, theme::spring);
                let h = theme::anim(ctx, id.with("chk_h"), if resp.hovered() { 1.0 } else { 0.0 }, 0.15, theme::ease_out);
                let br = Rect::from_center_size(pos2(r.min.x + 9.0, r.center().y), vec2(16.0, 16.0));
                ui.painter().rect(br, 4.0, theme::lerp_c(Color32::TRANSPARENT, pal.acc, t), Stroke::new(1.5, theme::lerp_c(theme::lerp_c(pal.faint, pal.mute, h), pal.acc, t)), StrokeKind::Inside);
                if t > 0.01 {
                    // the tick draws itself in
                    let pts = [br.min + vec2(3.8, 8.3), br.min + vec2(6.8, 11.2), br.min + vec2(12.3, 5.2)];
                    let k = (pop.min(1.0) * 2.0).min(2.0);
                    let mut line = vec![pts[0]];
                    if k <= 1.0 {
                        line.push(pts[0] + (pts[1] - pts[0]) * k);
                    } else {
                        line.push(pts[1]);
                        line.push(pts[1] + (pts[2] - pts[1]) * (k - 1.0));
                    }
                    ui.painter().add(Shape::line(line, Stroke::new(1.8, pal.on_acc)));
                }
                ui.painter().text(pos2(br.max.x + 8.0, r.center().y), Align2::LEFT_CENTER, "Don't ask again", FontId::proportional(13.0), theme::lerp_c(pal.mute, pal.ink, h));
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.spacing_mut().item_spacing.x = 8.0;
                    if pill_button(ui, pal, "Make default", true, true).clicked() || ui.input(|i| i.key_pressed(Key::Enter)) {
                        answer = Some(true);
                    }
                    if pill_button(ui, pal, "Not now", false, true).clicked() {
                        answer = Some(false);
                    }
                });
            });
        });
        if m.should_close() && answer.is_none() {
            answer = Some(false);
        }
        match answer {
            Some(true) => {
                // you've chosen; don't ask again whatever Windows reports
                crate::shell::set_flag("never_ask_default");
                crate::shell::open_default_settings();
                self.ask_default = AskDefault::Done;
                dialog_closed(ctx, id);
                self.toast(ctx, "Choose Previ for .pdf in the settings that just opened");
            }
            Some(false) => {
                if self.ask_never {
                    crate::shell::set_flag("never_ask_default");
                }
                self.ask_default = AskDefault::Done;
                dialog_closed(ctx, id);
            }
            None => {}
        }
    }

    fn confirm_dialog(&mut self, ctx: &Context, pal: &Pal) {
        let cid = Id::new(("confirm", self.export_seq));
        let Some(c) = self.confirm.take() else {
            dialog_closed(ctx, cid);
            return;
        };
        let mut answer = None;
        dialog_motion(ctx, cid);
        let m = Modal::new(cid).backdrop_color(Color32::TRANSPARENT).frame(Frame::NONE.fill(pal.raise).stroke(Stroke::new(1.0, pal.line)).corner_radius(16).inner_margin(Margin::same(20)).shadow(ctx.style().visuals.window_shadow)).show(ctx, |ui| {
            ui.set_width(380.0);
            ui.label(RichText::new(&c.title).font(FontId::new(15.0, FontFamily::Name("medium".into()))));
            ui.add_space(4.0);
            ui.label(RichText::new(&c.text).color(pal.mute));
            ui.add_space(16.0);
            ui.allocate_ui_with_layout(vec2(ui.available_width(), 34.0), Layout::right_to_left(Align::Center), |ui| {
                ui.spacing_mut().item_spacing.x = 8.0;
                if pill_button(ui, pal, &c.ok, true, true).clicked() || ui.input(|i| i.key_pressed(Key::Enter)) {
                    answer = Some(true);
                }
                if pill_button(ui, pal, "Cancel", false, true).clicked() {
                    answer = Some(false);
                }
            });
        });
        if m.should_close() {
            answer = Some(false);
        }
        match answer {
            Some(true) => match c.action {
                Pending::Open(paths) => self.open_paths(paths, None, true, false),
                Pending::CloseTab(id) => {
                    if let Some(i) = self.tab_index(id) {
                        self.close_tab(ctx, i);
                    }
                }
                Pending::CloseWindow => {
                    self.closing_window = true;
                    ctx.send_viewport_cmd(ViewportCommand::Close);
                }
            },
            Some(false) => {}
            None => self.confirm = Some(c),
        }
    }

    // ------------------------------------------------------------ input

    fn drops(&mut self, ctx: &Context) {
        let dropped: Vec<PathBuf> = ctx.input(|i| i.raw.dropped_files.iter().filter_map(|f| f.path.clone()).collect());
        if dropped.is_empty() {
            return;
        }
        let over_side = self.sidebar && ctx.input(|i| i.pointer.hover_pos()).map(|p| p.x < self.view.min.x).unwrap_or(false);
        if over_side && !self.pages.is_empty() {
            self.open_paths(dropped, Some(self.cur + 1), false, false);
        } else {
            self.open_docs(dropped);
        }
    }

    fn keys(&mut self, ctx: &Context) {
        let typing = ctx.wants_keyboard_input();
        let cmd = |k: Key| ctx.input_mut(|i| i.consume_key(Modifiers::COMMAND, k));
        let cmd_shift = |k: Key| ctx.input_mut(|i| i.consume_key(Modifiers::COMMAND | Modifiers::SHIFT, k));
        if cmd(Key::O) {
            self.open_dialog(None);
        }
        if cmd(Key::T) {
            self.open_new_tab_dialog();
        }
        if cmd(Key::W) {
            let a = self.active;
            self.request_close_tab(ctx, a);
        }
        let live: Vec<usize> = (0..self.tabs.len()).filter(|&k| self.tabs[k].closing.is_none()).collect();
        if live.len() > 1 {
            let pos = live.iter().position(|&k| k == self.active).unwrap_or(0);
            if let Some(back) = self.tab_cycle.take() {
                self.switch_tab(live[if back { (pos + live.len() - 1) % live.len() } else { (pos + 1) % live.len() }]);
            }
            for (n, key) in [Key::Num1, Key::Num2, Key::Num3, Key::Num4, Key::Num5, Key::Num6, Key::Num7, Key::Num8].iter().enumerate() {
                if cmd(*key) {
                    if let Some(&k) = live.get(n) {
                        self.switch_tab(k);
                    }
                }
            }
            if cmd(Key::Num9) {
                self.switch_tab(*live.last().unwrap());
            }
        }
        if self.pages.is_empty() {
            return;
        }
        if cmd(Key::S) {
            self.quick_save();
        }
        if cmd(Key::E) || cmd(Key::P) {
            self.open_export();
        }
        if cmd(Key::F) {
            self.open_find();
        }
        if cmd(Key::B) {
            self.sidebar = !self.sidebar;
        }
        if cmd(Key::G) {
            self.focus_page_input = true;
        }
        if cmd(Key::Equals) || cmd(Key::Plus) {
            self.fit = None;
            self.zoom_to(ctx, self.pending_zoom() * 1.25, None, 0.22);
        }
        if cmd(Key::Minus) {
            self.fit = None;
            self.zoom_to(ctx, self.pending_zoom() / 1.25, None, 0.22);
        }
        if cmd(Key::Num0) {
            self.do_fit(ctx, Fit::Page, true);
        }
        if typing {
            return;
        }
        if self.edit {
            if cmd_shift(Key::Z) || cmd(Key::Y) {
                self.restore(true);
            }
            if cmd(Key::Z) {
                self.restore(false);
            }
            if cmd(Key::D) {
                if let Some((pid, mid)) = self.mark_sel {
                    let keep = self.clip.take();
                    self.clip = self.mark(pid, mid).cloned();
                    self.paste_mark(Some(pid));
                    self.clip = keep;
                } else {
                    self.duplicate_pages();
                }
            }
            // Ctrl+C / X / V arrive as clipboard events, not key presses
            let (copy, cut, paste) = ctx.input(|i| (i.events.iter().any(|e| matches!(e, Event::Copy)), i.events.iter().any(|e| matches!(e, Event::Cut)), i.events.iter().any(|e| matches!(e, Event::Paste(_)))));
            if (copy || cut) && self.mark_sel.is_some() {
                let (pid, mid) = self.mark_sel.unwrap();
                self.clip = self.mark(pid, mid).cloned();
                // put something on the system clipboard so Ctrl+V comes back to us as a paste
                ctx.copy_text("Previ mark".into());
                if cut {
                    self.delete_mark();
                    self.toast(ctx, "Cut");
                } else {
                    self.toast(ctx, "Copied");
                }
            }
            let paste_key = ctx.input(|i| i.modifiers.command && i.key_pressed(Key::V));
            if (paste || paste_key) && self.clip.is_some() {
                self.paste_mark(None);
            }
        }
        if cmd(Key::A) {
            self.sel = self.pages.iter().map(|p| p.id).collect();
        }
        let ev: Vec<(Key, Modifiers)> = ctx.input(|i| i.events.iter().filter_map(|e| if let Event::Key { key, pressed: true, modifiers, .. } = e { Some((*key, *modifiers)) } else { None }).collect());
        let now = ctx.input(|i| i.time);
        for (k, m) in ev {
            if m.command || m.alt {
                continue;
            }
            match k {
                Key::E => {
                    let e = !self.edit;
                    self.set_edit(ctx, e);
                }
                Key::T | Key::D | Key::H | Key::R if !(self.edit && self.mark_sel.is_some() && false) => {
                    if !self.edit {
                        self.set_edit(ctx, true);
                    }
                    let t = match k {
                        Key::T => Tool::Text,
                        Key::D => Tool::Draw,
                        Key::H => Tool::Highlight,
                        _ => Tool::Redact,
                    };
                    self.set_tool(ctx, t);
                }
                Key::V if self.edit => self.tool = Tool::Select,
                Key::Escape => {
                    if self.find.open {
                        self.find.open = false;
                        self.find.rects = None;
                    } else if self.mark_sel.is_some() {
                        self.mark_sel = None;
                    } else if !self.sel.is_empty() {
                        self.sel.clear();
                    } else if self.edit {
                        if self.tool != Tool::Select {
                            self.tool = Tool::Select;
                        } else {
                            self.set_edit(ctx, false);
                        }
                    }
                }
                Key::Delete | Key::Backspace if self.edit => {
                    if self.mark_sel.is_some() {
                        self.delete_mark();
                    } else {
                        self.delete_pages(ctx);
                    }
                }
                Key::OpenBracket if self.edit => self.rotate(270),
                Key::CloseBracket if self.edit => self.rotate(90),
                Key::ArrowLeft | Key::ArrowRight | Key::ArrowUp | Key::ArrowDown if self.edit && self.mark_sel.is_some() => {
                    let st = if m.shift { 10.0 } else { 1.0 };
                    let (dx, dy) = match k {
                        Key::ArrowLeft => (-st, 0.0),
                        Key::ArrowRight => (st, 0.0),
                        Key::ArrowUp => (0.0, -st),
                        _ => (0.0, st),
                    };
                    if now - self.nudge_t > 0.8 {
                        self.snapshot();
                    }
                    self.nudge_t = now;
                    let (pid, mid) = self.mark_sel.unwrap();
                    if let Some(mk) = self.mark_mut(pid, mid) {
                        mk.offset(dx, dy);
                    }
                }
                Key::PageDown | Key::ArrowRight => {
                    let c = self.cur + 1;
                    self.goto(ctx, c);
                }
                Key::PageUp | Key::ArrowLeft => {
                    let c = self.cur.saturating_sub(1);
                    self.goto(ctx, c);
                }
                Key::ArrowDown => self.scroll.y += 60.0,
                Key::ArrowUp => self.scroll.y -= 60.0,
                Key::Space => self.scroll.y += if m.shift { -1.0 } else { 1.0 } * self.view.height() * 0.85,
                Key::Home => self.goto(ctx, 0),
                Key::End => {
                    let l = self.pages.len() - 1;
                    self.goto(ctx, l)
                }
                _ => {}
            }
        }
    }

    // ------------------------------------------------------------ render scheduling

    fn renders(&mut self, ctx: &Context) {
        let ppp = ctx.pixels_per_point();
        let now = ctx.input(|i| i.time);
        let settled = self.anim.is_none() && now - self.settle_t > 0.1;
        let mut tiles = vec![];
        let mut thumbs: Vec<ThumbKey> = vec![];
        let busy = self.eng.shared.0.lock().map(|w| w.busy.clone()).unwrap_or_default();
        let center = self.view.center();
        let margin = self.view.expand2(vec2(0.0, self.view.height() * 0.5));
        let mut cand: Vec<(f32, TileKey)> = vec![];
        for &(i, r) in &self.visible {
            let pg = &self.pages[i];
            let Some((s, idx)) = pg.src else { continue };
            let tk = ThumbKey { src: s as u32, idx: idx as u32, rot: pg.rot };
            if !self.thumbs.contains_key(&tk) && !thumbs.contains(&tk) {
                thumbs.push(tk);
            }
            if !settled || self.level == 0 {
                continue;
            }
            let (pw, ph) = self.disp(pg);
            let fw = self.page_px(pg, self.level, ppp) as f32;
            let fh = (ph * fw / pw).round().max(1.0);
            let k = r.width() / fw;
            let vr = r.intersect(margin);
            if vr.width() <= 0.0 || vr.height() <= 0.0 {
                continue;
            }
            let tx0 = ((vr.min.x - r.min.x) / k / TILE as f32).floor().max(0.0) as i32;
            let tx1 = (((vr.max.x - r.min.x) / k - 0.01) / TILE as f32).floor().min((fw / TILE as f32).ceil() - 1.0) as i32;
            let ty0 = ((vr.min.y - r.min.y) / k / TILE as f32).floor().max(0.0) as i32;
            let ty1 = (((vr.max.y - r.min.y) / k - 0.01) / TILE as f32).floor().min((fh / TILE as f32).ceil() - 1.0) as i32;
            for ty in ty0..=ty1 {
                for tx in tx0..=tx1 {
                    let key = TileKey { src: s as u32, idx: idx as u32, rot: pg.rot, level: fw as u32, tx: tx as u16, ty: ty as u16 };
                    if self.tiles.contains_key(&key) || busy.contains(&key) {
                        continue;
                    }
                    let c = r.min + vec2((tx as f32 + 0.5) * TILE as f32, (ty as f32 + 0.5) * TILE as f32) * k;
                    let mut d = c.distance(center);
                    if !self.view.contains(c) {
                        d += 10000.0;
                    }
                    cand.push((d, key));
                }
            }
        }
        cand.sort_by(|a, b| a.0.total_cmp(&b.0));
        tiles.extend(cand.into_iter().map(|c| c.1));
        for k in std::mem::take(&mut self.side_thumb_wants) {
            if !thumbs.contains(&k) {
                thumbs.push(k);
            }
        }
        self.eng.want(tiles, thumbs);
        // evict old textures
        // keep GPU memory small: a screenful of sharp tiles plus a little scroll-back, and the
        // thumbnails near what you're looking at
        if self.tiles.len() > 56 {
            let mut v: Vec<(u64, TileKey)> = self.tiles.iter().map(|(k, t)| (t.used, *k)).collect();
            v.sort();
            for (_, k) in v.iter().take(self.tiles.len() - 44) {
                self.tiles.remove(k);
            }
        }
        if self.thumbs.len() > 72 {
            let mut v: Vec<(u64, ThumbKey)> = self.thumbs.iter().map(|(k, t)| (t.used, *k)).collect();
            v.sort_by_key(|x| x.0);
            for (_, k) in v.iter().take(self.thumbs.len() - 56) {
                self.thumbs.remove(k);
            }
        }
        if let Some(i) = self.side_reveal_pending.take() {
            if self.sel.is_empty() {
                self.side_reveal = Some(i);
            }
        }
    }
}

fn sanitize(s: &str) -> String {
    let t: String = s.chars().map(|c| if r#"\/:*?"<>|"#.contains(c) { '-' } else { c }).collect();
    let t = t.trim().to_string();
    if t.is_empty() {
        "document".into()
    } else {
        t
    }
}

/// Points along a rounded rectangle's outline (closed), for dashed borders.
fn rounded_outline(r: Rect, rad: f32) -> Vec<Pos2> {
    let mut pts = vec![];
    let corners = [(r.right_top() + vec2(-rad, rad), -90.0f32), (r.right_bottom() + vec2(-rad, -rad), 0.0), (r.left_bottom() + vec2(rad, -rad), 90.0), (r.left_top() + vec2(rad, rad), 180.0)];
    for (c, a0) in corners {
        for k in 0..=8 {
            let a = (a0 + k as f32 * 11.25).to_radians();
            pts.push(c + vec2(a.cos(), a.sin()) * rad);
        }
    }
    pts.push(pts[0]);
    pts
}

/// The loading shimmer: a faint band sweeping across a page that hasn't rendered yet.
fn shimmer(p: &Painter, r: Rect, now: f64) {
    let phase = ((now % 1.4) / 1.4) as f32;
    let w = r.width() * 0.45;
    let cx = r.max.x + w - (r.width() + 2.0 * w) * phase;
    let mut mesh = egui::epaint::Mesh::default();
    let clear = Color32::TRANSPARENT;
    let tint = Color32::from_black_alpha(9);
    let xs = [(cx - w / 2.0, clear), (cx, tint), (cx + w / 2.0, clear)];
    for (k, (x, c)) in xs.iter().enumerate() {
        let x = x.clamp(r.min.x, r.max.x);
        mesh.colored_vertex(pos2(x, r.min.y), *c);
        mesh.colored_vertex(pos2(x, r.max.y), *c);
        if k > 0 {
            let i = (k as u32) * 2;
            mesh.add_triangle(i - 2, i - 1, i);
            mesh.add_triangle(i - 1, i + 1, i);
        }
    }
    p.add(mesh);
}

/// Web-style tooltips: `resp.tip("Find (Ctrl F)")` shows "Find" with a key chip for the part in
/// brackets, below the control, after a short delay.
trait Tip {
    fn tip(self, text: &str) -> Self;
}
#[derive(Clone)]
struct TipReq {
    id: Id,
    rect: Rect,
    text: String,
}
impl Tip for Response {
    fn tip(self, text: &str) -> Self {
        if self.hovered() && !text.is_empty() && !self.ctx.input(|i| i.pointer.any_down()) {
            self.ctx.data_mut(|d| d.insert_temp(Id::new("tip_req"), TipReq { id: self.id, rect: self.rect, text: text.to_string() }));
        }
        self
    }
}

#[derive(Clone, Copy, Default)]
struct TipState {
    id: Option<Id>,
    since: f64,
    last_shown: f64,
    blocked: Option<Id>,
}

fn tooltip_overlay(ctx: &Context, pal: &Pal) {
    let now = ctx.input(|i| i.time);
    let req = ctx.data_mut(|d| {
        let r = d.get_temp::<TipReq>(Id::new("tip_req"));
        d.remove::<TipReq>(Id::new("tip_req"));
        r
    });
    let mut st = ctx.data_mut(|d| d.get_temp::<TipState>(Id::new("tip_state"))).unwrap_or_default();
    let pressed = ctx.input(|i| i.pointer.any_pressed());
    let save = |st: TipState| ctx.data_mut(|d| d.insert_temp(Id::new("tip_state"), st));
    // any click hides the tooltip until the pointer moves on to something else
    if pressed {
        st.blocked = req.as_ref().map(|r| r.id).or(st.id).or(st.blocked);
    }
    let Some(req) = req else {
        st.id = None;
        if !ctx.input(|i| i.pointer.any_down()) {
            st.blocked = None;
        }
        save(st);
        return;
    };
    if st.blocked.is_some() && st.blocked != Some(req.id) {
        st.blocked = None;
    }
    if st.blocked == Some(req.id) {
        st.id = None;
        save(st);
        return;
    }
    if st.id != Some(req.id) {
        st.id = Some(req.id);
        st.since = now;
    }
    // quick when moving between buttons, a pause on first hover
    let warm = now - st.last_shown < 0.4;
    let delay = if warm { 0.08 } else { 0.45 };
    let age = now - st.since;
    if age < delay {
        save(st);
        ctx.request_repaint_after(std::time::Duration::from_secs_f64(delay - age + 0.005));
        return;
    }
    let shown_for = (age - delay) as f32;
    st.last_shown = now;
    save(st);
    if shown_for < 0.22 {
        ctx.request_repaint();
    } else {
        // keep "warm" ticking without redrawing every frame
        ctx.request_repaint_after(std::time::Duration::from_millis(300));
    }
    let (label, key) = match req.text.rfind(" (") {
        Some(k) if req.text.ends_with(')') => (req.text[..k].to_string(), Some(req.text[k + 2..req.text.len() - 1].replace("Ctrl+", "Ctrl "))),
        _ => (req.text.clone(), None),
    };
    let font = FontId::new(12.0, FontFamily::Name("medium".into()));
    let kfont = FontId::new(10.5, FontFamily::Name("medium".into()));
    let g = ctx.fonts(|f| f.layout_no_wrap(label, font.clone(), pal.bg));
    let kg = key.map(|k| ctx.fonts(|f| f.layout_no_wrap(k, kfont.clone(), pal.bg)));
    let kw = kg.as_ref().map(|k| k.size().x + 10.0 + 6.0).unwrap_or(0.0);
    let size = vec2(g.size().x + kw + 18.0, 26.0);
    let screen = ctx.screen_rect();
    let x = (req.rect.center().x - size.x / 2.0).clamp(8.0, screen.max.x - size.x - 8.0);
    let mut y = req.rect.max.y + 8.0;
    if y + 30.0 > screen.max.y {
        y = req.rect.min.y - 36.0;
    }
    let r = Rect::from_min_size(pos2(x, y), size);
    let t = theme::spring((shown_for / 0.2).min(1.0));
    let op = (shown_for / 0.14).min(1.0);
    let layer = LayerId::new(Order::Tooltip, Id::new("web_tip"));
    spring_layer(ctx, layer, r.center_top(), t, -3.0, 0.97);
    let mut p = ctx.layer_painter(layer);
    p.set_opacity(op);
    p.add(egui::epaint::Shadow { offset: [0, 6], blur: 16, spread: 0, color: Color32::from_black_alpha(70) }.as_shape(r, 7));
    p.rect_filled(r, 7.0, pal.ink);
    p.galley(pos2(r.min.x + 9.0, r.center().y - g.size().y / 2.0), g, pal.bg);
    if let Some(kg) = kg {
        let kr = Rect::from_min_size(pos2(r.max.x - 9.0 - kg.size().x - 10.0, r.center().y - 8.5), vec2(kg.size().x + 10.0, 17.0));
        p.rect_stroke(kr, 4.0, Stroke::new(1.0, pal.bg.gamma_multiply(0.3)), StrokeKind::Inside);
        p.galley(kr.center() - kg.size() / 2.0, kg, pal.bg);
    }
}
