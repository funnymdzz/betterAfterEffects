//! Phone timeline. The ruler owns scrubbing. Rows leave vertical motion to the
//! list; only a horizontal swipe starting on a key can move it. Two fingers
//! pan and scale time without moving a layer or a key.

use super::*;
use bae_ui::workbench::touch::{self as phone, BLUE, DIM, HIT, INK, LINE, label};
use egui::{FontId, Response, ScrollArea, Vec2};

fn tool(ui: &mut Ui, title: &str) -> bool {
    let clicked = ui
        .add_sized(
            [ui.available_width(), HIT],
            egui::Button::new(egui::RichText::new(title).size(16.0)),
        )
        .clicked();
    if clicked {
        ui.close();
    }
    clicked
}

fn sheet(key: &Response, contents: impl FnOnce(&mut Ui)) {
    let room = (key.ctx.content_rect().height() - 130.0).max(HIT * 2.0);
    // A long-press sheet is already open. The release must neither toggle it
    // through Popup::menu nor dismiss it as an outside click.
    let popup = if phone::suppress_tap(&key.ctx) {
        egui::Popup::from_response(key)
            .kind(egui::PopupKind::Menu)
            .open_memory(None)
            .close_behavior(egui::PopupCloseBehavior::IgnoreClicks)
    } else {
        egui::Popup::menu(key)
    };
    popup.id(key.id.with("sheet")).width(224.0).show(|ui| {
        ScrollArea::vertical().max_height(room).show(ui, contents);
    });
}

fn transform_keys(stage: &Stage, layer: &PrimPath, time: Time) -> Vec<KeyRef> {
    let key_time = query::to_key_time(stage, layer, time);
    props::transform_attrs(stage, layer)
        .into_iter()
        .filter(|attr| {
            query::attr_spec(stage, layer, attr)
                .is_some_and(|spec| spec.keyframes.contains_key(&key_time))
        })
        .map(|attr| KeyRef::new(layer.clone(), attr, key_time))
        .collect()
}

fn insert(ui: &mut Ui, cx: &mut PanelContext<'_>, active: bool) {
    if active {
        for (shape, name) in [
            ("rect", label("Rectangle", "矩形")),
            ("ellipse", label("Ellipse", "椭圆")),
            ("star", label("Star", "星形")),
        ] {
            if tool(ui, name) {
                cx.invoke_with(ids::NEW_LAYER, json!({"kind":"shape", "shape":shape}));
            }
        }
        for (kind, title) in [
            ("text", label("Text", "文本")),
            ("solid", label("Solid", "纯色")),
            ("null", label("Null object", "空对象")),
            ("adjustment", label("Adjustment layer", "调整图层")),
            ("camera", label("Camera", "摄像机")),
            ("light", label("Light", "灯光")),
        ] {
            if tool(ui, title) {
                cx.invoke_with(ids::NEW_LAYER, json!({"kind":kind}));
            }
        }
    }
    if tool(ui, label("New composition", "新建合成")) {
        cx.invoke(ids::NEW_COMP);
    }
    if tool(ui, label("Import media", "导入素材")) {
        cx.invoke(ids::IMPORT_FILE);
    }
}

fn tools(ui: &mut Ui, cx: &mut PanelContext<'_>, session: &SharedSession) {
    let (layers, has_keys) = {
        let s = session.lock();
        (s.selected_layers.clone(), !s.selected_keys.is_empty())
    };
    if has_keys {
        for (name, mode) in [
            (label("Easy ease", "缓动"), "easy_ease"),
            (label("Ease in", "缓入"), "ease_in"),
            (label("Ease out", "缓出"), "ease_out"),
        ] {
            if tool(ui, name) {
                cx.invoke_with(ids::EASE, json!({"mode":mode}));
            }
        }
        for (name, frames) in [
            (label("Keys −1 frame", "关键帧前移一帧"), -1),
            (label("Keys +1 frame", "关键帧后移一帧"), 1),
        ] {
            if tool(ui, name) {
                cx.invoke_with(ids::NUDGE_KEYS, json!({"frames":frames}));
            }
        }
        if tool(ui, label("Toggle hold", "切换定格")) {
            cx.invoke(ids::TOGGLE_HOLD);
        }
        if tool(ui, label("Delete selected keys", "删除所选关键帧")) {
            let keys = std::mem::take(&mut session.lock().selected_keys);
            if !keys.is_empty() {
                cx.invoke_with("key.delete", json!({"keys":keys}));
            }
        }
        ui.separator();
    }
    if !layers.is_empty() {
        if tool(ui, label("Layer properties", "图层属性")) {
            cx.open_panel("properties");
        }
        for (name, target) in [
            (label("Move layer up", "图层上移"), "forward"),
            (label("Move layer down", "图层下移"), "backward"),
        ] {
            if tool(ui, name) {
                session.lock().selected_keys.clear();
                cx.invoke_with(ids::ORDER, json!({"to":target}));
            }
        }
        for (name, action) in [
            (label("Duplicate layer", "复制图层"), ids::DUPLICATE),
            (label("Split layer", "拆分图层"), ids::SPLIT),
            (label("Trim in", "修剪入点"), ids::TRIM_IN),
            (label("Trim out", "修剪出点"), ids::TRIM_OUT),
        ] {
            if tool(ui, name) {
                let mut s = session.lock();
                s.selected_keys.clear();
                s.selected_effects.clear();
                s.selected_groups.clear();
                cx.invoke(action);
            }
        }
        if tool(ui, label("Lock layer", "锁定图层")) {
            actions::set_layer_switches(cx, &layers, "locked", bae_model::Value::Bool(true), None);
        }
        if tool(ui, label("Delete layer", "删除图层")) {
            let now = session.lock().active_time();
            cx.invoke_with("layer.delete", json!({"layers":layers,"time":now}));
        }
        ui.separator();
    }
    for (name, action) in [
        (label("Previous key", "上一关键帧"), ids::PREV_KEY),
        (label("Next key", "下一关键帧"), ids::NEXT_KEY),
        (label("Go to start", "到开头"), ids::GO_START),
        (label("Go to end", "到末尾"), ids::GO_END),
    ] {
        if tool(ui, name) {
            cx.invoke(action);
        }
    }
}

impl TimelinePanel {
    pub(super) fn touch_timeline(&mut self, ui: &mut Ui, cx: &mut PanelContext<'_>) {
        let session = common::session(cx.resources);
        session.lock().sync(cx.stage);
        let info = common::active_comp(cx.stage, &session);
        let (pressed, down, released, origin, pos, escape) = ui.input(|i| {
            (
                i.pointer.primary_pressed(),
                i.pointer.primary_down(),
                i.pointer.primary_released(),
                i.pointer.press_origin(),
                i.pointer.interact_pos(),
                i.key_pressed(egui::Key::Escape),
            )
        });
        let cancelled = !ui.is_enabled() || escape || phone::suppress_tap(ui.ctx());
        if cancelled || pressed || (!down && !released) || info.is_none() {
            self.drag = None;
            self.key_plan = None;
        }
        let full = ui.max_rect();
        let (head, _) = ui.allocate_exact_size(vec2(full.width(), HIT), Sense::hover());
        let right = |index: f32| {
            Rect::from_min_size(
                pos2(head.right() - HIT * index, head.top()),
                Vec2::splat(HIT),
            )
        };
        let title = Rect::from_min_max(head.min, right(3.0).left_bottom());
        phone::text(ui, title, label("Layers", "图层"), 18.0, INK);
        let more = phone::hit(ui, right(3.0), "edit", label("Actions", "操作"));
        for dx in [-7.0, 0.0, 7.0] {
            ui.painter()
                .circle_filled(more.rect.center() + vec2(dx, 0.0), 2.0, INK);
        }
        sheet(&more, |ui| tools(ui, cx, &session));
        let add = phone::icon(
            ui,
            right(2.0),
            Icon::Add,
            label("New layer", "新建图层"),
            INK,
        );
        sheet(&add, |ui| insert(ui, cx, info.is_some()));
        phone::expand_button(ui, right(1.0), false);
        ui.painter()
            .hline(head.x_range(), head.bottom(), Stroke::new(1.0, LINE));
        let Some(info) = info else {
            let mut rest = phone::region(ui, "no-comp", ui.available_rect_before_wrap());
            ScrollArea::vertical().show(&mut rest, |ui| insert(ui, cx, false));
            return;
        };
        let now = session.lock().time(&info.path);
        let (ruler, _) = ui.allocate_exact_size(vec2(full.width(), HIT), Sense::hover());
        let names = (full.width() * 0.285).clamp(100.0, 198.0);
        let left = ruler.left() + names;
        let graph = Rect::from_min_max(pos2(left, ruler.top()), full.max);
        let graph_w = graph.width().max(24.0);
        for (i, name, by) in [(0.0, "−", -0.14), (1.0, "+", 0.14)] {
            let r = Rect::from_min_size(
                ruler.min + vec2(i * names * 0.5, 0.0),
                vec2(names * 0.5, HIT),
            );
            ui.painter().text(
                r.center(),
                Align2::CENTER_CENTER,
                name,
                FontId::proportional(23.0),
                DIM,
            );
            if phone::hit(ui, r, name, name).clicked() {
                let next = (self.zoom + by).clamp(0.0, 1.0);
                self.zoom_to(next, &info, now);
            }
        }
        let mut axis = self.axis(&info, left, graph_w);
        let pinch = ui.input(|i| i.multi_touch().filter(|g| graph.contains(g.start_pos)));
        if pinch.is_some() {
            phone::mark_gesture(ui.ctx());
        }
        if let Some(g) = pinch
            && ui.is_enabled()
        {
            let anchor = g.center_pos.x;
            let time = axis.t(anchor - g.translation_delta.x);
            let span = Time((axis.span.0 as f64 / f64::from(g.zoom_delta.clamp(0.5, 2.0))) as i64);
            self.fit_span(&info, Time::ZERO, span, 1.0);
            let next = self.axis(&info, left, graph_w);
            self.scroll = time - (next.t(anchor) - next.start);
            axis = self.axis(&info, left, graph_w);
        }
        let track = Rect::from_min_max(graph.min, ruler.max);
        let pointer = ui.interact(track, ui.id().with("ruler"), Sense::click_and_drag());
        if pinch.is_none()
            && !phone::suppress_tap(ui.ctx())
            && (pointer.clicked() || pointer.dragged())
            && let Some(pos) = pointer.interact_pointer_pos()
        {
            let mut s = session.lock();
            if s.is_playing() {
                s.stop();
            }
            s.set_time(&info, axis.t(pos.x));
            s.selected_keys.clear();
            ui.ctx().request_repaint();
        }
        ticks(ui, track, axis, &info);
        let layers = self.layer_list(cx.stage, &info.path);
        let (selected, selected_keys) = {
            let s = session.lock();
            (s.selected_layers.clone(), s.selected_keys.clone())
        };
        if layers.paths.is_empty() {
            self.drag = None;
            self.key_plan = None;
            let mut list = phone::region(ui, "empty-timeline", ui.available_rect_before_wrap());
            ScrollArea::vertical().show(&mut list, |ui| insert(ui, cx, true));
            return;
        }
        // A pending drag owns no pointer and does not change the selection.
        // Let ScrollArea handle vertical swipes, even when they start on a key.
        if let Some(Drag::Keys { grabbed, keys, .. }) = &self.drag {
            let delta = pos
                .zip(origin)
                .map(|(p, start)| p - start)
                .unwrap_or_default();
            let moving = self.key_plan.is_some();
            if !layers.paths.contains(&grabbed.path)
                || query::is_locked(cx.stage, &grabbed.path)
                || bae_ui::read_only::locked(ui)
                || pos.is_none()
                || (!moving && delta.y.abs() >= 6.0 && delta.y.abs() >= delta.x.abs())
            {
                self.drag = None;
                self.key_plan = None;
            } else if moving || (down && delta.x.abs() >= 6.0) {
                if !moving {
                    ui.ctx().set_dragged_id(ui.id().with("move-transform-keys"));
                    select_layer(&session, cx.stage, &grabbed.path, egui::Modifiers::NONE);
                    let mut s = session.lock();
                    if s.is_playing() {
                        s.stop();
                    }
                    s.selected_keys = keys.clone();
                }
                self.key_plan = self.plan_key_drag(
                    cx.stage,
                    &info,
                    &axis,
                    &[],
                    &layers.paths,
                    now,
                    pos.map(|p| p.x),
                    false,
                );
            }
        }
        ScrollArea::vertical()
            .id_salt(("layers", &info.path))
            .auto_shrink([false, false])
            .show_rows(ui, HIT, layers.paths.len(), |ui, rows| {
                for i in rows {
                    let layer = &layers.paths[i];
                    let (row, _) =
                        ui.allocate_exact_size(vec2(ui.available_width(), HIT), Sense::hover());
                    // Give each virtual row its own ID scope without pushing a
                    // second layout item into ScrollArea::show_rows.
                    let row_ui = phone::region(ui, layer.as_str(), row);
                    let ui = &row_ui;
                    let name = Rect::from_min_max(row.min, pos2(left, row.bottom()));
                    let eye = Rect::from_min_size(row.min, Vec2::splat(HIT));
                    let title = Rect::from_min_max(eye.right_top(), name.max);
                    let lane = Rect::from_min_max(pos2(left, row.top()), row.max);
                    let on = selected.contains(layer);
                    if on {
                        ui.painter()
                            .rect_filled(name, 0.0, Color32::from_rgb(21, 70, 111));
                    }
                    let locked = query::is_locked(cx.stage, layer);
                    let attr = if !has_switch(cx.stage, layer, "enabled") {
                        "audio_enabled"
                    } else {
                        "enabled"
                    };
                    let visible = bool_attr(cx.stage, layer, attr);
                    let glyph = if locked {
                        Icon::Lock
                    } else if attr == "enabled" {
                        Icon::Eye
                    } else {
                        Icon::Speaker
                    };
                    let name = &*layers.read[i].0;
                    phone::text(ui, title, name, 15.0, if visible { INK } else { DIM });
                    let timing = query::layer_timing(cx.stage, layer);
                    let start = axis.x(timing.in_point.min(timing.out_point));
                    let end = axis.x(timing.in_point.max(timing.out_point));
                    let clip = ui.painter().with_clip_rect(lane);
                    let bar = Rect::from_min_max(
                        pos2(start, row.top() + 7.0),
                        pos2(end, row.bottom() - 7.0),
                    );
                    let tint = theme::label_color(label_of(cx.stage, layer));
                    clip.rect_filled(
                        bar,
                        5.0,
                        if on {
                            BLUE
                        } else {
                            tint.gamma_multiply(if visible { 0.86 } else { 0.35 })
                        },
                    );
                    let times =
                        self.closed_group_keys(cx.stage, layer, &format!("{layer}#transform"));
                    let begin = times.partition_point(|t| *t < axis.start);
                    let end = times.partition_point(|t| *t <= axis.start + axis.span);
                    let times = &times[begin..end];
                    let mut prev = f32::NEG_INFINITY;
                    for &time in times {
                        let x = axis.x(time);
                        let key_time = query::to_key_time(cx.stage, layer, time);
                        let moving = self.key_plan.as_ref().filter(|plan| {
                            plan.keys
                                .iter()
                                .any(|k| k.path == *layer && k.time == key_time)
                        });
                        let highlighted = moving.is_some()
                            || selected_keys
                                .iter()
                                .any(|key| key.path == *layer && key.time == key_time);
                        if !highlighted && x - prev < 3.0 {
                            continue;
                        }
                        prev = x;
                        let x = moving.map_or(x, |plan| axis.x(plan.map(time)));
                        let r = Rect::from_center_size(pos2(x, row.center().y), Vec2::splat(15.0));
                        if highlighted {
                            let center = r.center();
                            let outline = vec![
                                pos2(center.x, r.top() - 2.0),
                                pos2(r.right() + 2.0, center.y),
                                pos2(center.x, r.bottom() + 2.0),
                                pos2(r.left() - 2.0, center.y),
                            ];
                            clip.add(Shape::convex_polygon(
                                outline,
                                Color32::from_rgb(255, 211, 76),
                                Stroke::new(2.0, Color32::from_rgb(12, 25, 40)),
                            ));
                        } else {
                            icons::paint(&clip, r, Icon::Keyframe, INK);
                        }
                    }
                    ui.painter()
                        .hline(row.x_range(), row.bottom(), Stroke::new(1.0, LINE));
                    let ink = if visible || locked { INK } else { DIM };
                    if phone::icon(
                        ui,
                        eye,
                        glyph,
                        label("Visibility / unlock", "可见性 / 解锁"),
                        ink,
                    )
                    .clicked()
                        && !cancelled
                    {
                        let (attr, value) = if locked {
                            ("locked", false)
                        } else {
                            (attr, !visible)
                        };
                        actions::set_layer_switches(
                            cx,
                            [layer],
                            attr,
                            bae_model::Value::Bool(value),
                            None,
                        );
                    }
                    if !visible && !locked {
                        ui.painter().line_segment(
                            [
                                eye.center() - Vec2::splat(9.0),
                                eye.center() + Vec2::splat(9.0),
                            ],
                            Stroke::new(2.0, DIM),
                        );
                    }
                    let row_key = phone::hit(ui, title, "layer", name);
                    let long = !locked && !cancelled && phone::long_pressed(ui, &row_key);
                    if long {
                        select_layer(&session, cx.stage, layer, egui::Modifiers::NONE);
                        egui::Popup::open_id(ui.ctx(), row_key.id.with("sheet"));
                    }
                    let track_key = phone::hit(ui, lane, "track", name);
                    let nearest = |x: f32| {
                        times
                            .iter()
                            .copied()
                            .min_by(|a, b| {
                                (axis.x(*a) - x).abs().total_cmp(&(axis.x(*b) - x).abs())
                            })
                            .filter(|t| (axis.x(*t) - x).abs() <= 14.0)
                    };
                    let available = !locked && !cancelled && !phone::suppress_tap(ui.ctx());
                    if available
                        && pressed
                        && down
                        && track_key.is_pointer_button_down_on()
                        && !bae_ui::read_only::locked(ui)
                        && let Some(start) = origin
                        && let Some(time) = nearest(start.x)
                    {
                        let keys = transform_keys(cx.stage, layer, time);
                        if let Some(grabbed) = keys.first().cloned() {
                            self.drag = Some(Drag::Keys {
                                origin: start.x,
                                keys,
                                grabbed,
                                scale: false,
                            });
                        }
                    }
                    if available
                        && self.key_plan.is_none()
                        && (row_key.clicked() || track_key.clicked())
                    {
                        select_layer(&session, cx.stage, layer, egui::Modifiers::NONE);
                        if row_key.double_clicked() {
                            cx.open_panel("properties");
                        }
                        if track_key.clicked()
                            && let Some(pos) = track_key.interact_pointer_pos()
                        {
                            let nearest = nearest(pos.x);
                            let keys = nearest
                                .map(|t| transform_keys(cx.stage, layer, t))
                                .unwrap_or_default();
                            if bae_ui::clicks::double_clicked(&track_key)
                                && let Some(time) = nearest
                                && let Some((attr, kind)) = keys.iter().find_map(|k| {
                                    crate::dialogs::TransformKind::of_attr(&k.attr)
                                        .map(|kind| (k.attr.as_str(), kind))
                                })
                            {
                                crate::dialogs::transform_value(
                                    cx,
                                    &info.path,
                                    std::slice::from_ref(layer),
                                    time,
                                    kind,
                                    Some(attr),
                                );
                            }
                            let mut s = session.lock();
                            if s.is_playing() {
                                s.stop();
                            }
                            s.set_time(&info, nearest.unwrap_or_else(|| axis.t(pos.x)));
                            s.selected_keys = keys;
                        }
                        ui.ctx().request_repaint();
                    }
                    let sheet_id = row_key.id.with("sheet");
                    if long || egui::Popup::is_id_open(ui.ctx(), sheet_id) {
                        sheet(&row_key, |ui| tools(ui, cx, &session));
                    }
                }
            });
        if released || cancelled || phone::suppress_tap(ui.ctx()) {
            if let Some(plan) = self.key_plan.take()
                && released
                && !cancelled
                && !phone::suppress_tap(ui.ctx())
            {
                self.commit_key_drag(cx, &session, &plan);
            }
            self.drag = None;
        }
        let x = axis.x(session.lock().time(&info.path));
        let p = ui.painter().with_clip_rect(graph);
        let top = track.top() + 23.0;
        p.vline(x, top..=full.bottom(), Stroke::new(2.0, BLUE));
        p.add(Shape::convex_polygon(
            vec![
                pos2(x - 8.0, top),
                pos2(x + 8.0, top),
                pos2(x + 8.0, top + 9.0),
                pos2(x, top + 17.0),
                pos2(x - 8.0, top + 9.0),
            ],
            BLUE,
            Stroke::NONE,
        ));
    }
}

fn ticks(ui: &Ui, ruler: Rect, axis: TimeAxis, info: &CompInfo) {
    let p = ui.painter().with_clip_rect(ruler);
    let fps = info.frame_rate.as_f64();
    let seconds = axis.span.0 as f64 / info.frame_duration().0.max(1) as f64 / fps;
    let step = seconds * 52.0 / f64::from(ruler.width().max(1.0));
    let exponent = 10.0_f64.powf(step.max(0.001).log10().floor());
    let step = [1.0, 2.0, 5.0, 10.0]
        .into_iter()
        .map(|n| n * exponent)
        .find(|n| *n >= step)
        .unwrap_or(1.0);
    let minor = (step / 5.0).max(1.0 / fps);
    let start = axis.start.0 as f64 / info.frame_duration().0.max(1) as f64 / fps;
    let first = (start / minor).ceil() as i64;
    for i in first..=first + (seconds / minor).ceil() as i64 {
        let secs = i as f64 * minor;
        let t = info.frame_rate.frame_to_time((secs * fps).round() as i64);
        let x = axis.x(t);
        let major = i % 5 == 0;
        if major {
            let title = if step < 1.0 {
                format!("{secs:.2}s")
            } else {
                format!("{secs:.0}s")
            };
            p.text(
                pos2(x, ruler.top() + 13.0),
                Align2::CENTER_CENTER,
                title,
                FontId::proportional(13.0),
                INK,
            );
        }
        let bottom = ruler.bottom() - 4.0;
        p.vline(
            x,
            (bottom - if major { 15.0 } else { 6.0 })..=bottom,
            Stroke::new(1.0, DIM),
        );
    }
    p.hline(
        ruler.x_range(),
        ruler.bottom() - 0.5,
        Stroke::new(1.0, LINE),
    );
}
