// UI half of App (included from app.rs so it shares private types).

impl eframe::App for App {
    fn update(&mut self, ctx: &Context, _frame: &mut eframe::Frame) {
        self.frame += 1;
        if cfg!(debug_assertions) && std::env::var_os("PREVI_FRAMES").is_some() && self.frame % 30 == 0 {
            eprintln!("frame {} t={:.2}", self.frame, ctx.input(|i| i.time));
        }
        self.pump(ctx);
        let pal = theme::pal(ctx);
        self.drops(ctx);
        if self.confirm.is_none() && self.export.is_none() {
            self.keys(ctx);
        }
        self.top_bar(ctx, &pal);
        self.side_panel(ctx, &pal);
        CentralPanel::default().frame(Frame::NONE.fill(pal.canvas)).show(ctx, |ui| self.viewer(ui, &pal));
        self.edit_toolbar(ctx, &pal);
        self.find_bar(ctx, &pal);
        self.overlays(ctx, &pal);
        self.export_dialog(ctx, &pal);
        self.confirm_dialog(ctx, &pal);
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
    let press = theme::anim(ctx, resp.id.with("p"), if down { 0.96 } else { 1.0 }, 0.12, theme::ease_out);
    let isc = theme::anim(ctx, resp.id.with("i"), if hov { 1.08 } else { 1.0 }, 0.25, theme::spring);
    (h, press, isc, down)
}

/// An icon button (32×32 by default).
fn ibtn(ui: &mut Ui, pal: &Pal, ic: Ic, tip: &str, enabled: bool, on: bool) -> Response {
    ibtn_sized(ui, pal, ic, tip, enabled, on, 32.0)
}

fn ibtn_sized(ui: &mut Ui, pal: &Pal, ic: Ic, tip: &str, enabled: bool, on: bool, size: f32) -> Response {
    let (r, resp) = ui.allocate_exact_size(vec2(size, size), if enabled { Sense::click() } else { Sense::hover() });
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
    if !tip.is_empty() {
        resp.on_hover_text(tip)
    } else {
        resp
    }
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
            (theme::lerp_c(base, pal.ink, ink), Stroke::new(1.0, theme::lerp_c(pal.line2, pal.ink, ink)), theme::lerp_c(pal.ink, pal.bg, ink))
        }
        Btn::Plain => (if down { pal.press } else { theme::lerp_c(Color32::TRANSPARENT, pal.hover, h) }, Stroke::NONE, pal.ink),
    };
    p.rect(br, 8.0, bg.gamma_multiply(op * dis), Stroke::new(stroke.width, stroke.color.gamma_multiply(op * dis)), StrokeKind::Inside);
    if kind == Btn::Primary && enabled {
        // inner top highlight
        p.hline(br.shrink(6.0).x_range(), br.min.y + 1.0, Stroke::new(1.0, Color32::from_white_alpha((38.0 * op) as u8)));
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
                if ibtn(ui, pal, Ic::Sidebar, "Toggle sidebar (Ctrl+B)", true, false).clicked() {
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
                            let r = ui.add(TextEdit::singleline(&mut self.page_input).desired_width(40.0).horizontal_align(Align::Center).frame(false).font(FontId::proportional(13.0)).margin(Margin::symmetric(2, 5)));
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
                if tbtn(ui, pal, None, "Export", Btn::Primary, has, false).on_hover_text("Export (Ctrl+E)").clicked() {
                    self.open_export();
                }
                set_rise(rise_at(0.05));
                let er = tbtn(ui, pal, Some(Ic::Edit), "Edit", Btn::Ghost, has, self.edit).on_hover_text("Edit mode (E)");
                if er.clicked() {
                    let e = !self.edit;
                    self.set_edit(ctx, e);
                }
                if tbtn(ui, pal, Some(Ic::Open), "Open", Btn::Plain, true, false).on_hover_text("Open (Ctrl+O)").clicked() {
                    self.open_dialog(None);
                }
                if doc_t > 0.0 {
                    let (dy, op) = rise_at(0.05);
                    set_rise((dy, op * doc_t));
                    if ibtn(ui, pal, Ic::Search, "Find (Ctrl+F)", true, self.find.open).clicked() {
                        self.find.open = !self.find.open;
                        self.find.focus = self.find.open;
                    }
                    ui.add_space(4.0);
                    ui.scope(|ui| {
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
                            if resp.on_hover_text("Fit page / fit width (Ctrl+0)").clicked() {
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

    // ------------------------------------------------------------ sidebar

    fn side_panel(&mut self, ctx: &Context, pal: &Pal) {
        let t = ctx.animate_bool_with_time(Id::new("side_anim"), self.sidebar, 0.24);
        if t <= 0.0 {
            return;
        }
        let w = 196.0 * ease(t);
        SidePanel::left("side").exact_width(w).resizable(false).show_separator_line(false).frame(Frame::NONE.fill(pal.panel)).show(ctx, |ui| {
            let full = ui.max_rect();
            ui.painter().vline(full.max.x, full.y_range(), Stroke::new(1.0, pal.line));
            ui.multiply_opacity(t);
            ui.horizontal(|ui| {
                ui.add_space(16.0);
                ui.label(RichText::new("Pages").size(11.5).color(pal.mute).strong());
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.add_space(16.0);
                    ui.label(RichText::new(self.pages.len().to_string()).size(11.5).color(pal.faint));
                });
            });
            if self.edit && !self.pages.is_empty() {
                TopBottomPanel::bottom("side_acts").frame(Frame::NONE.inner_margin(Margin::symmetric(8, 8))).show_inside(ui, |ui| {
                    let n = self.sel.len();
                    ui.vertical_centered(|ui| {
                        ui.label(RichText::new(if n > 0 { format!("{n} page{} selected", if n > 1 { "s" } else { "" }) } else { format!("Page {}", self.cur + 1) }).size(11.5).color(pal.mute));
                    });
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 8.0;
                        ui.add_space(6.0);
                        if ibtn(ui, pal, Ic::RotL, "Rotate left ([)", true, false).clicked() {
                            self.rotate(270);
                        }
                        if ibtn(ui, pal, Ic::RotR, "Rotate right (])", true, false).clicked() {
                            self.rotate(90);
                        }
                        if ibtn(ui, pal, Ic::Dup, "Duplicate (Ctrl+D)", true, false).clicked() {
                            self.duplicate_pages();
                        }
                        if ibtn(ui, pal, Ic::Trash, "Delete (Del)", true, false).clicked() {
                            self.delete_pages(ctx);
                        }
                    });
                });
            }
            self.thumb_list(ui, pal);
        });
    }

    fn thumb_list(&mut self, ui: &mut Ui, pal: &Pal) {
        let ctx = ui.ctx().clone();
        // layout
        let mut tops = Vec::with_capacity(self.pages.len());
        let mut y = 8.0;
        let mut sizes = Vec::with_capacity(self.pages.len());
        for pg in &self.pages {
            let (w, h) = self.disp(pg);
            let tw = if w >= h { 132.0 } else { (132.0 * w / h).round() };
            let th = (tw * h / w).round();
            tops.push(y);
            sizes.push(vec2(tw, th));
            y += th + 30.0;
        }
        let total = y + 10.0;
        let mut sa = ScrollArea::vertical().id_salt("thumbs").auto_shrink([false, false]);
        if let Some(i) = self.side_reveal.take() {
            if let Some(t) = tops.get(i) {
                sa = sa.vertical_scroll_offset((t - 120.0).max(0.0));
            }
        }
        let mut clicked: Option<(usize, Modifiers)> = None;
        let mut menu_for: Option<usize> = None;
        let mut drag_start: Option<usize> = None;
        let mut drag_over: Option<usize> = None;
        let mut released = false;
        let mut thumb_wants: Vec<ThumbKey> = vec![];
        sa.show_viewport(ui, |ui, vp| {
            let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), total), Sense::hover());
            let mut painter = ui.painter().clone();
            let now = ctx.input(|i| i.time);
            let open_k = theme::ease_out(((now - self.doc_t0) / 0.6) as f32);
            if open_k < 1.0 {
                painter.set_opacity(open_k);
                ctx.request_repaint();
            }
            let first = tops.partition_point(|t| *t + 300.0 < vp.min.y);
            let ptr = ctx.input(|i| i.pointer.hover_pos());
            for i in first..self.pages.len() {
                if tops[i] > vp.max.y + 200.0 {
                    break;
                }
                let pg = &self.pages[i];
                let sz = sizes[i];
                let box_r = Rect::from_min_size(pos2(rect.center().x - sz.x / 2.0, rect.min.y + tops[i]), sz);
                let item = box_r.expand2(vec2(10.0, 6.0)).with_max_y(box_r.max.y + 22.0);
                let resp = ui.interact(item, Id::new(("th", pg.id)), Sense::click_and_drag());
                let sel = self.sel.contains(&pg.id);
                let hov = theme::anim(&ctx, resp.id.with("h"), if resp.hovered() { 1.0 } else { 0.0 }, 0.2, theme::ease_out);
                let rise_k = theme::ease_out(((now - self.doc_t0 - 0.03 * (i.min(8) as f64)) / 0.4) as f32);
                let lift = vec2(0.0, -2.0 * hov + 10.0 * (1.0 - rise_k));
                let br = box_r.translate(lift);
                let dragged = matches!(&self.drag, Drag::Thumbs { ids, .. } if ids.contains(&pg.id));
                let alpha = if dragged { 0.35 } else { 1.0 };
                if sel {
                    painter.add(egui::epaint::Shadow { offset: [0, 6], blur: 18, spread: 0, color: pal.acc.gamma_multiply(0.35) }.as_shape(br, 4));
                    painter.rect_stroke(br.expand(2.0), 5.0, Stroke::new(2.0, pal.acc), StrokeKind::Outside);
                } else {
                    painter.add(egui::epaint::Shadow { offset: [0, 2], blur: (4.0 + 8.0 * hov) as u8, spread: 0, color: Color32::from_black_alpha((30.0 + 40.0 * hov) as u8) }.as_shape(br, 3));
                }
                painter.rect_filled(br, 3.0, Color32::WHITE.gamma_multiply(alpha));
                if let Some((s, idx)) = pg.src {
                    let k = ThumbKey { src: s as u32, idx: idx as u32, rot: pg.rot };
                    if let Some(t) = self.thumbs.get(&k) {
                        painter.image(t.tex.id(), br, Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), Color32::WHITE.gamma_multiply(alpha));
                    } else {
                        thumb_wants.push(k);
                    }
                }
                painter.rect_stroke(br, 3.0, Stroke::new(1.0, pal.line), StrokeKind::Inside);
                let cur = i == self.cur;
                let label = (i + 1).to_string();
                let lc = if sel { pal.on_acc } else if cur { pal.ink } else { pal.faint };
                let g = painter.layout_no_wrap(label, FontId::proportional(11.5), lc);
                let lr = Rect::from_center_size(pos2(br.center().x, box_r.max.y + 12.0), g.size() + vec2(12.0, 4.0));
                if sel {
                    painter.rect_filled(lr, 5.0, pal.acc);
                } else if cur {
                    painter.rect_filled(lr, 5.0, pal.hover);
                }
                painter.galley(lr.center() - g.size() / 2.0, g, lc);
                if resp.clicked() {
                    clicked = Some((i, ctx.input(|i| i.modifiers)));
                }
                if resp.secondary_clicked() {
                    menu_for = Some(i);
                }
                if self.edit && resp.drag_started() {
                    drag_start = Some(i);
                }
                resp.context_menu(|ui| {
                    self.page_menu(ui, i);
                });
            }
            if let (Drag::Thumbs { .. }, Some(p)) = (&self.drag, ptr) {
                // drop position: before the first thumb whose middle is below the pointer
                let rel = p.y - rect.min.y;
                let mut at = self.pages.len();
                for (k, t) in tops.iter().enumerate() {
                    if rel < t + sizes[k].y / 2.0 {
                        at = k;
                        break;
                    }
                }
                drag_over = Some(at);
                let ly = if at < tops.len() { rect.min.y + tops[at] - 9.0 } else { rect.min.y + total - 18.0 };
                painter.line_segment([pos2(rect.min.x + 24.0, ly), pos2(rect.max.x - 24.0, ly)], Stroke::new(3.0, pal.acc));
                // autoscroll near the edges
                if p.y < vp.min.y + rect.min.y + 40.0 || p.y > ui.clip_rect().max.y - 40.0 {
                    ui.scroll_with_delta(vec2(0.0, if p.y < ui.clip_rect().min.y + 40.0 { 8.0 } else { -8.0 }));
                }
            }
            released = ctx.input(|i| i.pointer.primary_released());
        });
        self.side_thumb_wants = thumb_wants;
        if let Some((i, m)) = clicked {
            let id = self.pages[i].id;
            if m.shift {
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
        }
        if let Some(i) = menu_for {
            let id = self.pages[i].id;
            if !self.sel.contains(&id) {
                self.sel = [id].into();
                self.sel_anchor = Some(id);
            }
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

    fn page_menu(&mut self, ui: &mut Ui, i: usize) {
        let ctx = ui.ctx().clone();
        let n = self.sel.len().max(1);
        let many = if n > 1 { format!(" {n} pages") } else { String::new() };
        if !self.edit {
            if ui.button(format!("Export{}…", if n > 1 { &many } else { " page" })).clicked() {
                self.open_export_sel();
                ui.close_menu();
            }
            if ui.button("Edit pages").clicked() {
                self.set_edit(&ctx, true);
                ui.close_menu();
            }
            return;
        }
        if ui.button("Rotate left").clicked() {
            self.rotate(270);
            ui.close_menu();
        }
        if ui.button("Rotate right").clicked() {
            self.rotate(90);
            ui.close_menu();
        }
        if ui.button(format!("Duplicate{many}")).clicked() {
            self.duplicate_pages();
            ui.close_menu();
        }
        ui.separator();
        let last = self.last_selected().max(i);
        if ui.button("Insert blank page after").clicked() {
            self.insert_blank(&ctx, last);
            ui.close_menu();
        }
        if ui.button("Insert PDF after…").clicked() {
            ui.close_menu();
            self.open_dialog(Some(last + 1));
        }
        ui.separator();
        if ui.button(format!("Export{}…", if n > 1 { &many } else { " page" })).clicked() {
            self.open_export_sel();
            ui.close_menu();
        }
        ui.separator();
        if ui.button(RichText::new(format!("Delete{many}")).color(theme::pal(&ctx).danger)).clicked() {
            self.delete_pages(&ctx);
            ui.close_menu();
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
        if resized && self.anim.is_none() {
            if let Some(f) = self.fit {
                let z = self.fit_value(f);
                if (z - self.zoom).abs() > 1e-4 {
                    self.do_fit(&ctx, f, false);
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
        // a freshly opened document pops in: fades up and grows from 96%
        let open_k = theme::ease_out(((now - self.doc_t0) / 0.45) as f32);
        if open_k < 1.0 {
            painter.set_opacity(open_k);
            ctx.request_repaint();
        }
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
            let r = if open_k < 1.0 { Rect::from_center_size(r.center(), r.size() * (0.96 + 0.04 * open_k)) } else { r };
            visible.push((i, r));
        }
        let mut touched_tiles = vec![];
        let mut touched_thumbs = vec![];
        for &(i, r) in &visible {
            let pg = &self.pages[i];
            painter.add(egui::epaint::Shadow { offset: [0, 8], blur: 24, spread: 0, color: Color32::from_black_alpha(if pal.dark { 80 } else { 30 }) }.as_shape(r, 3));
            painter.add(egui::epaint::Shadow { offset: [0, 1], blur: 2, spread: 0, color: Color32::from_black_alpha(15) }.as_shape(r, 3));
            painter.rect_filled(r, 3.0, Color32::WHITE);
            painter.rect_stroke(r, 3.0, Stroke::new(1.0, Color32::from_black_alpha(13)), StrokeKind::Outside);
            if let Some((s, idx)) = pg.src {
                let tk = ThumbKey { src: s as u32, idx: idx as u32, rot: pg.rot };
                if let Some(t) = self.thumbs.get(&tk) {
                    painter.image(t.tex.id(), r, Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), Color32::WHITE);
                    touched_thumbs.push(tk);
                } else {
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
                                painter.image(t.tex.id(), tr, Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), Color32::WHITE);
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
        self.visible = visible.iter().map(|(i, r)| (*i, *r)).collect();

        self.view_input(&ctx, &resp, &rects, off, pal);
        self.text_editor(ui, &rects, off, pal);
        self.scrollbars(ui, &rects, total, pal);
        if self.find.want_jump {
            self.jump_to_hit(&ctx, &rects);
        }
        resp.context_menu(|ui| self.view_menu(ui));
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
                            pc.line_segment([pos2(x, rr.max.y), pos2(x + rr.height(), rr.min.y)], Stroke::new(3.0, Color32::from_white_alpha(16)));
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
                self.drag = Drag::Pan { last: pos };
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
                    } else {
                        self.drag = Drag::Pan { last: pos };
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

    fn view_menu(&mut self, ui: &mut Ui) {
        let ctx = ui.ctx().clone();
        let Some((pid, mark)) = self.ctx_target else {
            ui.close_menu();
            return;
        };
        let Some(i) = self.pages.iter().position(|p| p.id == pid) else { return };
        if !self.edit {
            if ui.button("Export this page…").clicked() {
                self.sel = [pid].into();
                self.open_export_sel();
                ui.close_menu();
            }
            if ui.button("Edit").clicked() {
                self.set_edit(&ctx, true);
                ui.close_menu();
            }
            return;
        }
        if let Some(mid) = mark {
            if ui.button("Copy").clicked() {
                self.clip = self.mark(pid, mid).cloned();
                ui.close_menu();
            }
            if ui.button("Duplicate").clicked() {
                let keep = self.clip.take();
                self.clip = self.mark(pid, mid).cloned();
                self.paste_mark(Some(pid));
                self.clip = keep;
                ui.close_menu();
            }
            if ui.button("Bring to front").clicked() {
                self.snapshot();
                if let Some(p) = self.page_mut(pid) {
                    if let Some(k) = p.marks.iter().position(|m| m.id() == mid) {
                        let m = p.marks.remove(k);
                        p.marks.push(m);
                    }
                }
                ui.close_menu();
            }
            ui.separator();
            if ui.button(RichText::new("Delete").color(theme::pal(&ctx).danger)).clicked() {
                self.mark_sel = Some((pid, mid));
                self.delete_mark();
                ui.close_menu();
            }
            return;
        }
        self.sel = [pid].into();
        if ui.add_enabled(self.clip.is_some(), Button::new("Paste")).clicked() {
            self.paste_mark(Some(pid));
            ui.close_menu();
        }
        ui.separator();
        if ui.button("Rotate page right").clicked() {
            self.rotate(90);
            ui.close_menu();
        }
        if ui.button("Insert blank page after").clicked() {
            self.insert_blank(&ctx, i);
            ui.close_menu();
        }
        if ui.button("Insert PDF after…").clicked() {
            ui.close_menu();
            self.open_dialog(Some(i + 1));
        }
        ui.separator();
        if ui.button(RichText::new("Delete page").color(theme::pal(&ctx).danger)).clicked() {
            self.delete_pages(&ctx);
            ui.close_menu();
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
            Frame::NONE.fill(pal.raise).stroke(Stroke::new(1.0, pal.line)).corner_radius(14).inner_margin(Margin::same(5)).shadow(ui.visuals().popup_shadow).show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 2.0;
                    let tools = [(Tool::Select, Ic::Select, "Select & move (V)", ""), (Tool::Text, Ic::Text, "Text (T)", "Text"), (Tool::Draw, Ic::Draw, "Draw (D)", "Draw"), (Tool::Highlight, Ic::Highlight, "Highlight (H)", "Highlight"), (Tool::Redact, Ic::Redact, "Redact (R): permanently removes what's underneath when you export", "Redact")];
                    let mut rects = vec![];
                    let start = ui.cursor().min;
                    let ind = ui.painter().add(Shape::Noop);
                    for (tool, ic, tip, label) in tools {
                        let font = FontId::proportional(13.0);
                        let g = (!label.is_empty()).then(|| ui.painter().layout_no_wrap(label.to_string(), font, pal.ink));
                        let w = 34.0 + g.as_ref().map(|g| g.size().x + 4.0).unwrap_or(0.0);
                        let (r, resp) = ui.allocate_exact_size(vec2(w, 32.0), Sense::click());
                        let on = self.tool == tool;
                        let c = if on { pal.acc } else if resp.hovered() { pal.ink } else { pal.mute };
                        icon(ui.painter(), Rect::from_min_size(r.min, vec2(34.0, 32.0)), ic, c);
                        if let Some(g) = g {
                            ui.painter().galley(pos2(r.min.x + 30.0, r.center().y - g.size().y / 2.0), g, c);
                        }
                        if resp.on_hover_text(tip).clicked() {
                            self.set_tool(ctx, tool);
                        }
                        rects.push((tool, r));
                    }
                    if let Some((_, r)) = rects.iter().find(|(t, _)| *t == self.tool) {
                        let x = theme::anim(ctx, Id::new("ind_x"), r.min.x - start.x, 0.3, theme::spring);
                        let w = theme::anim(ctx, Id::new("ind_w"), r.width(), 0.3, theme::spring);
                        ui.painter().set(ind, Shape::rect_filled(Rect::from_min_size(pos2(start.x + x, r.min.y), vec2(w, r.height())), 9.0, pal.acc_soft));
                    }
                    ui.add_space(6.0);
                    let (sep, _) = ui.allocate_exact_size(vec2(1.0, 20.0), Sense::hover());
                    ui.painter().rect_filled(sep, 0.0, pal.line);
                    ui.add_space(6.0);
                    for c in COLORS {
                        let (r, resp) = ui.allocate_exact_size(vec2(24.0, 32.0), Sense::click());
                        let hv = ctx.animate_bool_with_time(resp.id.with("h"), resp.hovered(), 0.12);
                        let rad = 8.0 + 1.5 * hv;
                        ui.painter().circle(r.center(), rad, c32(c), Stroke::new(1.0, pal.line));
                        if self.color == c {
                            ui.painter().circle_stroke(r.center(), rad + 3.0, Stroke::new(1.5, pal.acc));
                        }
                        if resp.clicked() {
                            self.color = c;
                            self.apply_style(Some(c), None);
                        }
                    }
                    ui.add_space(6.0);
                    Frame::NONE.stroke(Stroke::new(1.0, pal.line)).corner_radius(8).show(ui, |ui| {
                        ui.spacing_mut().item_spacing.x = 0.0;
                        if ibtn(ui, pal, Ic::Minus, "Smaller", true, false).clicked() {
                            self.size = (self.size - if self.size > 24.0 { 4.0 } else { 1.0 }).max(4.0);
                            self.apply_style(None, Some(self.size));
                        }
                        ui.add_sized(vec2(28.0, 32.0), Label::new(RichText::new(format!("{:.0}", self.size)).size(13.0)));
                        if ibtn(ui, pal, Ic::Plus, "Bigger", true, false).clicked() {
                            self.size = (self.size + if self.size >= 24.0 { 4.0 } else { 1.0 }).min(144.0);
                            self.apply_style(None, Some(self.size));
                        }
                    });
                    ui.add_space(6.0);
                    let (sep, _) = ui.allocate_exact_size(vec2(1.0, 20.0), Sense::hover());
                    ui.painter().rect_filled(sep, 0.0, pal.line);
                    ui.add_space(4.0);
                    if ibtn(ui, pal, Ic::Undo, "Undo (Ctrl+Z)", !self.undo.is_empty(), false).clicked() {
                        self.restore(false);
                    }
                    if ibtn(ui, pal, Ic::Redo, "Redo (Ctrl+Y)", !self.redo.is_empty(), false).clicked() {
                        self.restore(true);
                    }
                    ui.add_space(2.0);
                    if ui.add(Button::new(RichText::new("Done").color(pal.acc).strong()).frame(false).min_size(vec2(56.0, 32.0))).on_hover_text("Leave edit mode (E)").clicked() {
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
                        ui.label(RichText::new(&msg).color(pal.bg).size(13.0).strong());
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
        if let Some((label, f)) = self.busy.clone() {
            Area::new(Id::new("busy")).order(Order::Tooltip).fixed_pos(pos2(self.view.center().x, self.view.min.y + 16.0)).pivot(Align2::CENTER_TOP).interactable(false).show(ctx, |ui| {
                Frame::NONE.fill(pal.raise).stroke(Stroke::new(1.0, pal.line)).corner_radius(12).inner_margin(Margin::symmetric(16, 12)).shadow(ui.visuals().popup_shadow).show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.add(Spinner::new().size(14.0).color(pal.acc));
                        ui.label(RichText::new(label).strong());
                        if f >= 0.0 {
                            ui.add(ProgressBar::new(f).desired_width(120.0).desired_height(4.0).fill(pal.acc));
                        }
                    });
                });
            });
            ctx.request_repaint();
        }
        // zoom and page HUDs
        for (id, t0, text, align, pos) in [
            ("zhud", self.zoom_hud, format!("{:.0}%", self.pending_zoom() * 100.0), Align2::CENTER_BOTTOM, pos2(self.view.center().x, self.view.max.y - 28.0)),
        ] {
            let age = (now - t0) as f32;
            if self.pages.is_empty() || age > 1.2 || self.toast.is_some() && id == "zhud" {
                continue;
            }
            let a = (age / 0.12).min(1.0).min(((1.2 - age) / 0.35).max(0.0));
            Area::new(Id::new(id)).order(Order::Foreground).fixed_pos(pos).pivot(align).interactable(false).show(ctx, |ui| {
                ui.multiply_opacity(a * 0.92);
                Frame::NONE.fill(pal.ink).corner_radius(99).inner_margin(Margin::symmetric(12, 6)).show(ui, |ui| {
                    ui.label(RichText::new(text).color(pal.bg).strong().size(12.5));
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
        // update ready
        if let Some(v) = self.update.clone() {
            Area::new(Id::new("upd")).order(Order::Foreground).fixed_pos(pos2(self.view.min.x + 16.0, self.view.max.y - 16.0)).pivot(Align2::LEFT_BOTTOM).show(ctx, |ui| {
                Frame::NONE.fill(pal.raise).stroke(Stroke::new(1.0, pal.line)).corner_radius(12).inner_margin(Margin::symmetric(14, 8)).shadow(ui.visuals().popup_shadow).show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.label(RichText::new(format!("Previ {v} is ready")).strong());
                        ui.add_space(6.0);
                        if pill_button(ui, pal, "Later", false, true).clicked() {
                            self.update = None;
                        }
                        if pill_button(ui, pal, "Restart now", true, true).clicked() {
                            if self.dirty() {
                                self.toast(ctx, "Export your changes first, or it will update next time you open Previ");
                            } else {
                                crate::updates::restart_into_update();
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
        let Some(mut d) = self.export.take() else {
            dialog_closed(ctx, Id::new("export"));
            return;
        };
        let mut go = false;
        let mut close = false;
        let has_ch = !self.chapters().is_empty();
        if !has_ch && d.split == Split::Chapters {
            d.split = Split::One;
        }
        dialog_motion(ctx, Id::new("export"));
        let m = Modal::new(Id::new("export")).backdrop_color(Color32::TRANSPARENT).frame(Frame::NONE.fill(pal.raise).stroke(Stroke::new(1.0, pal.line)).corner_radius(16).inner_margin(Margin::same(20)).shadow(ctx.style().visuals.window_shadow)).show(ctx, |ui| {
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
            let chip = |ui: &mut Ui, on: bool, text: &str, enabled: bool| -> bool {
                let font = FontId::new(13.0, FontFamily::Name("medium".into()));
                let g = ui.painter().layout_no_wrap(text.to_string(), font, pal.ink);
                let (r, resp) = ui.allocate_exact_size(vec2(g.size().x + 24.0, 32.0), if enabled { Sense::click() } else { Sense::hover() });
                let t = ui.ctx().animate_bool_with_time(resp.id.with("on"), on, 0.15);
                let h = ui.ctx().animate_bool_with_time(resp.id.with("h"), resp.hovered() && enabled, 0.12);
                let stroke = theme::lerp_c(theme::lerp_c(pal.line, pal.faint, h), pal.acc, t);
                ui.painter().rect(r, 9.0, theme::lerp_c(Color32::TRANSPARENT, pal.acc_soft, t), Stroke::new(1.0, stroke), StrokeKind::Inside);
                let fc = if !enabled { pal.faint } else { theme::lerp_c(theme::lerp_c(pal.mute, pal.ink, h), pal.acc, t) };
                ui.painter().galley(r.center() - g.size() / 2.0, g, fc);
                enabled && resp.clicked()
            };
            let section = |ui: &mut Ui, t: &str| {
                ui.add_space(6.0);
                ui.label(RichText::new(t).size(12.0).color(pal.mute));
            };
            section(ui, "Pages");
            ui.horizontal_wrapped(|ui| {
                if chip(ui, d.pages == PagesSel::All, "All", true) {
                    d.pages = PagesSel::All;
                }
                let sl = if self.sel.is_empty() { "Selected".to_string() } else { format!("Selected ({})", self.sel.len()) };
                if chip(ui, d.pages == PagesSel::Selected, &sl, !self.sel.is_empty()) {
                    d.pages = PagesSel::Selected;
                }
                if chip(ui, d.pages == PagesSel::Custom, "Custom range", true) {
                    d.pages = PagesSel::Custom;
                    d.focus_custom = true;
                }
            });
            if d.pages == PagesSel::Custom {
                let (r, bad) = Self::parse_ranges(&d.custom, self.pages.len());
                ui.horizontal(|ui| {
                    let te = Frame::NONE.fill(pal.bg).stroke(Stroke::new(1.0, if bad { pal.danger } else { pal.line })).corner_radius(9).inner_margin(Margin::symmetric(10, 8)).show(ui, |ui| {
                        ui.add(TextEdit::singleline(&mut d.custom).hint_text("e.g. 1-3, 7, 10-").desired_width(300.0).frame(false))
                    });
                    if d.focus_custom {
                        te.inner.request_focus();
                        d.focus_custom = false;
                    }
                    let n: usize = r.iter().map(|x| x.1.len()).sum();
                    ui.label(RichText::new(if bad { "Check the range".to_string() } else { format!("{n} page{}", if n == 1 { "" } else { "s" }) }).size(12.0).color(if bad { pal.danger } else { pal.faint }));
                });
            }
            if d.fmt == Fmt::Pdf {
                section(ui, "Split into");
                ui.horizontal_wrapped(|ui| {
                    for (s, t, en) in [(Split::One, "One file", true), (Split::Ranges, "File per range", true), (Split::Every, "Every N pages", true), (Split::Chapters, "File per chapter", has_ch), (Split::Single, "File per page", true)] {
                        if chip(ui, d.split == s, t, en) {
                            d.split = s;
                        }
                    }
                });
                let hint = match d.split {
                    Split::One => "Everything goes into a single PDF.",
                    Split::Ranges if d.pages == PagesSel::Custom => "Each range you type becomes its own PDF: \"1-3, 7-9\" gives two files.",
                    Split::Ranges => "Each unbroken run of pages becomes its own PDF.",
                    Split::Every => "Splits into equal chunks of pages.",
                    Split::Chapters => "Uses the PDF's bookmarks: one file per top-level chapter.",
                    Split::Single => "Every page becomes its own PDF.",
                };
                ui.label(RichText::new(hint).size(12.0).color(pal.faint));
                if d.split == Split::Every {
                    ui.horizontal(|ui| {
                        ui.label(RichText::new("Pages per file").size(12.0).color(pal.mute));
                        Frame::NONE.fill(pal.bg).stroke(Stroke::new(1.0, pal.line)).corner_radius(9).inner_margin(Margin::symmetric(10, 6)).show(ui, |ui| {
                            ui.add(TextEdit::singleline(&mut d.every).desired_width(48.0).frame(false));
                        });
                    });
                }
            }
            section(ui, "Format");
            ui.horizontal_wrapped(|ui| {
                for (f, t) in [(Fmt::Pdf, "PDF"), (Fmt::Png, "PNG images"), (Fmt::Jpg, "JPG images")] {
                    if chip(ui, d.fmt == f, t, true) {
                        d.fmt = f;
                    }
                }
            });
            if d.fmt != Fmt::Pdf {
                ui.horizontal(|ui| {
                    ui.label(RichText::new("Resolution").size(12.0).color(pal.mute));
                    for (v, t) in [(96.0, "Screen"), (150.0, "150 dpi"), (300.0, "300 dpi")] {
                        if chip(ui, d.dpi == v, t, true) {
                            d.dpi = v;
                        }
                    }
                });
            }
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
            ui.add_space(12.0);
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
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

    fn confirm_dialog(&mut self, ctx: &Context, pal: &Pal) {
        let Some(c) = self.confirm.take() else {
            dialog_closed(ctx, Id::new("confirm"));
            return;
        };
        let mut answer = None;
        dialog_motion(ctx, Id::new("confirm"));
        let m = Modal::new(Id::new("confirm")).backdrop_color(Color32::TRANSPARENT).frame(Frame::NONE.fill(pal.raise).stroke(Stroke::new(1.0, pal.line)).corner_radius(16).inner_margin(Margin::same(20)).shadow(ctx.style().visuals.window_shadow)).show(ctx, |ui| {
            ui.set_width(380.0);
            ui.label(RichText::new(&c.title).font(FontId::new(15.0, FontFamily::Name("medium".into()))));
            ui.add_space(4.0);
            ui.label(RichText::new(&c.text).color(pal.mute));
            ui.add_space(14.0);
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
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
            self.open_paths(dropped, None, true, true);
        }
    }

    fn keys(&mut self, ctx: &Context) {
        let typing = ctx.wants_keyboard_input();
        let cmd = |k: Key| ctx.input_mut(|i| i.consume_key(Modifiers::COMMAND, k));
        let cmd_shift = |k: Key| ctx.input_mut(|i| i.consume_key(Modifiers::COMMAND | Modifiers::SHIFT, k));
        if cmd(Key::O) {
            self.open_dialog(None);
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
            self.find.open = true;
            self.find.focus = true;
        }
        if cmd(Key::B) {
            self.sidebar = !self.sidebar;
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
            if self.mark_sel.is_some() && cmd(Key::C) {
                let (pid, mid) = self.mark_sel.unwrap();
                self.clip = self.mark(pid, mid).cloned();
                self.toast(ctx, "Copied");
            }
            if self.clip.is_some() && cmd(Key::V) {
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
        if self.tiles.len() > 160 {
            let mut v: Vec<(u64, TileKey)> = self.tiles.iter().map(|(k, t)| (t.used, *k)).collect();
            v.sort();
            for (_, k) in v.iter().take(self.tiles.len() - 140) {
                self.tiles.remove(k);
            }
        }
        if self.thumbs.len() > 600 {
            let mut v: Vec<(u64, ThumbKey)> = self.thumbs.iter().map(|(k, t)| (t.used, *k)).collect();
            v.sort_by_key(|x| x.0);
            for (_, k) in v.iter().take(self.thumbs.len() - 500) {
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
