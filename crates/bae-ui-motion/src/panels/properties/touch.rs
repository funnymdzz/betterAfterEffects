//! Direct manipulation of the selected layer. Drags go through the same live
//! preview and grouped commit as Properties on desktop; typing is explicit.

use super::*;
use crate::common::Edit;
use bae_ui::dialog::{self, Outcome};
use bae_ui::workbench::touch::{self as phone, BLUE, DIM, FIELD, HIT, INK, LINE, label};
use egui::{Align2, FontId, Id, ScrollArea, Vec2};

#[derive(Default)]
pub(super) struct Editor {
    input: Option<Input>,
    drag: Option<Drag>,
    details: bool,
}

struct Input {
    attr: String,
    title: String,
    layer: PrimPath,
    time: Time,
    axis: usize,
    initial: Value,
    text: String,
    focused: bool,
}

struct Drag {
    id: Id,
    layer: PrimPath,
    attr: String,
    initial: Value,
    time: Time,
    last: Value,
}

fn numbers(v: &Value) -> &[f64] {
    match v {
        Value::Float(n) => std::slice::from_ref(n),
        Value::Vec2(v) => v,
        Value::Vec3(v) => v,
        _ => &[],
    }
}

fn replace(initial: &Value, index: usize, number: f64, linked: bool) -> Value {
    let mut value = initial.clone();
    let components: &mut [f64] = match &mut value {
        Value::Float(x) => std::slice::from_mut(x),
        Value::Vec2(x) => x,
        Value::Vec3(x) => x,
        _ => return value,
    };
    if linked && components[index] != 0.0 {
        let factor = number / components[index];
        for x in components.iter_mut() {
            *x *= factor;
        }
    }
    components[index] = number;
    if components.iter().all(|n| n.is_finite()) {
        value
    } else {
        initial.clone()
    }
}

fn clamp(stage: &Stage, path: &PrimPath, attr: &str, number: f64) -> f64 {
    if attr == "transform:opacity" {
        return number.clamp(0.0, 100.0);
    }
    common::value_range(stage, path, attr).map_or(number, |(min, max)| number.clamp(min, max))
}

impl Input {
    fn show(&mut self, ui: &Ui, cx: &mut PanelContext<'_>, session: &SharedSession) -> bool {
        let id = Id::new("phone.precise-value");
        let mut number = None;
        let action = dialog::window_inset(ui.ctx(), id, &self.title, egui::Margin::same(8), |ui| {
            // The original desktop-sized field plus two 72 dp buttons clipped
            // on a 320 dp phone.  Keep both actions visible and give the number
            // field all remaining room, so numeric input remains recoverable
            // after rotation or an IME resize.
            let button_width = if ui.available_width() < 360.0 {
                64.0
            } else {
                72.0
            };
            let spacing = ui.spacing().item_spacing.x;
            let field_width = (ui.available_width() - button_width * 2.0 - spacing * 2.0 - 8.0)
                .clamp(104.0, 220.0);
            ui.horizontal(|ui| {
                let field = ui.add_sized(
                    [field_width, HIT],
                    egui::TextEdit::singleline(&mut self.text)
                        .id(id.with("number"))
                        .font(FontId::proportional(20.0)),
                );
                if !std::mem::replace(&mut self.focused, true) {
                    field.request_focus();
                    dialog::select_all(ui.ctx(), field.id, &self.text);
                }
                if field.has_focus() {
                    phone::numeric_field();
                }
                number = widgets::eval(&self.text.replace(',', "."));
                if ui
                    .add_sized(
                        [button_width, HIT],
                        egui::Button::new(label("Cancel", "取消")),
                    )
                    .clicked()
                {
                    return Outcome::Cancel;
                }
                let ok = egui::Button::new(label("Apply", "确定"))
                    .fill(BLUE)
                    .min_size(vec2(button_width, HIT));
                if ui.add_enabled(number.is_some(), ok).clicked() {
                    return Outcome::Ok;
                }
                dialog::keys(ui.ctx(), number.is_some())
            })
            .inner
        });
        if action == Some(Outcome::Ok)
            && let Some(n) = number
        {
            let n = clamp(cx.stage, &self.layer, &self.attr, n);
            let linked = query::constrained(cx.stage, &self.layer, &self.attr);
            let value = replace(&self.initial, self.axis, n, linked);
            common::apply_edit(
                cx,
                session,
                &self.layer,
                &self.attr,
                self.time,
                Edit::Commit(value),
            );
        }
        if matches!(action, Some(Outcome::Ok | Outcome::Cancel))
            || dialog::closed_by_title_bar(ui.ctx(), id)
        {
            ui.memory_mut(|m| m.surrender_focus(id.with("number")));
            return false;
        }
        true
    }
}

impl PropertiesPanel {
    pub(super) fn touch_panel(&mut self, ui: &mut Ui, cx: &mut PanelContext<'_>) {
        let session = common::session(cx.resources);
        session.lock().sync(cx.stage);
        let layers = session.lock().selected_layers.clone();
        let now = session.lock().active_time();
        let Some(layer) = layers.first().filter(|p| cx.stage.has_prim(p)) else {
            self.touch = Editor::default();
            common::empty_hint(
                ui,
                label("No layer selected", "未选择图层"),
                label(
                    "Tap a layer on the canvas or timeline.",
                    "在画布或时间轴上点按图层。",
                ),
            );
            return;
        };
        if self
            .touch
            .input
            .as_ref()
            .is_some_and(|v| v.layer != *layer || v.time != now)
        {
            self.touch.input = None;
        }
        let locked = query::is_locked(cx.stage, layer) || bae_ui::read_only::locked(ui);
        let (head, _) = ui.allocate_exact_size(vec2(ui.available_width(), HIT), Sense::hover());
        let reset = Rect::from_min_size(head.right_top() - vec2(HIT, 0.0), Vec2::splat(HIT));
        let name = query::display_name_of(cx.stage, layer);
        let title = format!("{name}   /   {}", label("Transform", "变换"));
        phone::text(
            ui,
            Rect::from_min_max(head.min, reset.left_bottom()),
            &title,
            17.0,
            INK,
        );
        if phone::icon(
            ui,
            reset,
            Icon::ResetValue,
            label("Reset transform", "重置变换"),
            DIM,
        )
        .clicked()
            && !locked
        {
            cx.invoke(ids::RESET_TRANSFORM);
        }
        let mut body = phone::region(ui, "transform-fields", ui.available_rect_before_wrap());
        if locked || self.touch.input.is_some() {
            body.disable();
        }
        ScrollArea::vertical()
            .id_salt(layer)
            .auto_shrink([false, false])
            .show(&mut body, |ui| {
                let mut attrs = props::transform_attrs(cx.stage, layer);
                // Keep the four most used rows together. Anchor point and 3D-only
                // fields remain accessible without shrinking those four targets.
                attrs.sort_by_key(|a| match *a {
                    "transform:position" => 0,
                    "transform:scale" => 1,
                    "transform:rotation" => 2,
                    "transform:opacity" => 3,
                    _ => 4,
                });
                for attr in attrs {
                    let value = session
                        .lock()
                        .preview_value(layer, attr)
                        .cloned()
                        .or_else(|| {
                            common::current_value(
                                self.eval.get(cx.stage),
                                cx.stage,
                                layer,
                                attr,
                                now,
                            )
                        });
                    let Some(value) = value.filter(|v| !numbers(v).is_empty()) else {
                        continue;
                    };
                    let (row, _) =
                        ui.allocate_exact_size(vec2(ui.available_width(), HIT), Sense::hover());
                    let mut child = phone::region(ui, attr, row);
                    self.touch
                        .row(&mut child, cx, &session, &layers, attr, &value, now);
                }
                let name = if self.touch.details {
                    label("Hide details", "收起详细属性")
                } else {
                    label("All properties", "全部属性")
                };
                if ui
                    .add_sized([ui.available_width(), HIT], egui::Button::new(name))
                    .clicked()
                {
                    self.touch.details = !self.touch.details;
                }
                if self.touch.details {
                    ScrollArea::horizontal().show(ui, |ui| {
                        ui.set_min_width(340.0);
                        self.panel_ui(ui, cx);
                    });
                }
            });
        if let Some(v) = &mut self.touch.input
            && (locked || !v.show(ui, cx, &session))
        {
            self.touch.input = None;
        }
        // A canceled Android contact can disappear without a drag_stopped.
        if let Some(d) = &self.touch.drag
            && (!ui.input(|i| i.pointer.primary_down()) || locked || d.layer != *layer)
        {
            common::apply_edit(cx, &session, &d.layer, &d.attr, d.time, Edit::Cancel);
            self.touch.drag = None;
        }
    }
}

impl Editor {
    #[allow(clippy::too_many_arguments)]
    fn row(
        &mut self,
        ui: &mut Ui,
        cx: &mut PanelContext<'_>,
        session: &SharedSession,
        layers: &[PrimPath],
        attr: &str,
        value: &Value,
        now: Time,
    ) {
        let layer = &layers[0];
        let locked = query::is_locked(cx.stage, layer) || bae_ui::read_only::locked(ui);
        let row = ui.max_rect();
        let name = common::attr_label(None, attr, common::is_3d(cx.stage, layer));
        let key = Rect::from_min_max(row.right_top() - vec2(HIT, 0.0), row.max);
        let kt = query::to_key_time(cx.stage, layer, now);
        let spec = query::attr_spec(cx.stage, layer, attr);
        let current = spec.is_some_and(|s| s.keyframes.contains_key(&kt));
        let animated = spec.is_some_and(|s| s.is_animated());
        let glyph = if current {
            Icon::Keyframe
        } else {
            Icon::KeyframeOutline
        };
        let desc = if current {
            label("Remove keyframe", "移除关键帧")
        } else {
            label("Add keyframe", "添加关键帧")
        };
        if phone::icon(
            ui,
            key,
            glyph,
            desc,
            if animated && !locked { BLUE } else { DIM },
        )
        .clicked()
            && !locked
        {
            cx.invoke_with(ids::TOGGLE_KEY, json!({"attr":attr}));
        }
        let left = row.left() + (row.width() * 0.285).clamp(70.0, 156.0);
        phone::text(
            ui,
            Rect::from_min_max(row.min, pos2(left - 2.0, row.bottom())),
            &name,
            16.0,
            INK,
        );
        let mut fields = Rect::from_min_max(pos2(left, row.top()), key.left_bottom());
        let linked = query::constrained(cx.stage, layer, attr);
        if attr == "transform:scale" {
            let chain = Rect::from_min_size(fields.min, vec2(HIT, fields.height()));
            if phone::icon(
                ui,
                chain,
                Icon::Link,
                label("Constrain proportions", "约束比例"),
                if linked { BLUE } else { DIM },
            )
            .clicked()
                && !locked
            {
                cx.invoke_with("attr.constrain", json!({"paths":layers,"attr":attr,"on":!linked,"time":kt,"match_dimensions":false}));
            }
            fields.min.x += HIT;
        }
        let nums = numbers(value);
        let count = if common::is_3d(cx.stage, layer) {
            nums.len()
        } else {
            nums.len().min(2)
        };
        let count = if attr == "transform:scale" && linked {
            1
        } else {
            count
        };
        if attr == "transform:opacity" && fields.width() > 142.0 {
            let slider = Rect::from_min_max(fields.min, fields.right_bottom() - vec2(84.0, 0.0));
            let rail = slider.shrink2(vec2(10.0, 0.0));
            let x = rail.left() + rail.width() * (nums[0] as f32 / 100.0).clamp(0.0, 1.0);
            let y = rail.center().y;
            ui.painter()
                .hline(rail.x_range(), y, Stroke::new(4.0, FIELD));
            ui.painter()
                .hline(rail.left()..=x, y, Stroke::new(4.0, BLUE));
            ui.painter().circle_filled(pos2(x, y), 8.0, INK);
            self.field(
                ui, cx, session, layer, attr, &name, value, 0, linked, now, slider, true,
            );
            fields.min.x = slider.right() + 4.0;
        }
        let width = fields.width() / count as f32;
        for (axis, n) in nums.iter().take(count).enumerate() {
            let r = Rect::from_min_size(
                fields.min + vec2(axis as f32 * width, 0.0),
                vec2(width, fields.height()),
            );
            let axis_name = if count > 1 { ["X", "Y", "Z"][axis] } else { "" };
            let suffix = match attr {
                "transform:scale" | "transform:opacity" => "%",
                a if a.starts_with("transform:rotation") => "°",
                _ => "",
            };
            let value_text = if n.fract().abs() < 0.001 {
                format!("{n:.0}")
            } else {
                format!("{n:.2}")
            };
            let shown = format!("{axis_name}  {value_text}{suffix}");
            ui.painter()
                .rect_filled(r.shrink2(vec2(3.0, 6.0)), 7.0, FIELD);
            let font = (width / (shown.len() as f32 * 0.62 + 1.0)).clamp(11.0, 17.0);
            ui.painter().with_clip_rect(r.shrink(3.0)).text(
                r.center(),
                Align2::CENTER_CENTER,
                shown,
                FontId::proportional(font),
                INK,
            );
            self.field(
                ui,
                cx,
                session,
                layer,
                attr,
                &format!("{name} {axis_name}"),
                value,
                axis,
                linked,
                now,
                r,
                false,
            );
        }
        ui.painter()
            .hline(row.x_range(), row.bottom() - 0.5, Stroke::new(1.0, LINE));
    }

    #[allow(clippy::too_many_arguments)]
    fn field(
        &mut self,
        ui: &Ui,
        cx: &mut PanelContext<'_>,
        session: &SharedSession,
        layer: &PrimPath,
        attr: &str,
        title: &str,
        value: &Value,
        axis: usize,
        linked: bool,
        now: Time,
        rect: Rect,
        slider: bool,
    ) {
        let id = ui.id().with((layer, attr, axis, slider));
        let resp = ui
            .interact(rect, id, Sense::click_and_drag())
            .labeled(egui::WidgetType::Button, title);
        if !ui.is_enabled() {
            return;
        }
        let cancel = ui.input(|i| {
            i.multi_touch().is_some()
                || i.key_pressed(egui::Key::Escape)
                || i.events.iter().any(|e| {
                    matches!(
                        e,
                        egui::Event::Touch {
                            phase: egui::TouchPhase::Cancel,
                            ..
                        }
                    )
                })
        });
        if cancel {
            if let Some(d) = self.drag.take() {
                common::apply_edit(cx, session, &d.layer, &d.attr, d.time, Edit::Cancel);
            }
            return;
        }
        let slider_value = |x: f32| {
            f64::from(((x - rect.left() - 10.0) / (rect.width() - 20.0)).clamp(0.0, 1.0)) * 100.0
        };
        if resp.clicked() {
            session.lock().stop();
            if slider {
                if let Some(pos) = resp.interact_pointer_pos() {
                    common::apply_edit(
                        cx,
                        session,
                        layer,
                        attr,
                        now,
                        Edit::Commit(Value::Float(slider_value(pos.x).round())),
                    );
                }
            } else {
                self.input = Some(Input {
                    attr: attr.to_owned(),
                    title: title.to_owned(),
                    layer: layer.clone(),
                    time: now,
                    axis,
                    initial: value.clone(),
                    text: numbers(value)[axis].to_string(),
                    focused: false,
                });
            }
        }
        if resp.drag_started()
            && let Some((p, origin)) =
                ui.input(|i| i.pointer.interact_pos().zip(i.pointer.press_origin()))
        {
            let delta = p - origin;
            if delta.x.abs() >= delta.y.abs() {
                session.lock().stop();
                self.drag = Some(Drag {
                    id,
                    layer: layer.clone(),
                    attr: attr.to_owned(),
                    initial: value.clone(),
                    time: now,
                    last: value.clone(),
                });
            }
        }
        if let Some(d) = &mut self.drag
            && d.id == id
        {
            if resp.dragged()
                && let Some((p, origin)) =
                    ui.input(|i| i.pointer.interact_pos().zip(i.pointer.press_origin()))
            {
                let speed = if attr == "transform:position" {
                    2.0
                } else {
                    0.5
                };
                let n = if slider {
                    slider_value(p.x).round()
                } else {
                    numbers(&d.initial)[axis] + f64::from(p.x - origin.x) * speed
                };
                d.last = replace(&d.initial, axis, clamp(cx.stage, layer, attr, n), linked);
                common::apply_edit(cx, session, layer, attr, d.time, Edit::Live(d.last.clone()));
                ui.ctx().request_repaint();
            }
            if resp.drag_stopped() {
                let edit = if d.last == d.initial {
                    Edit::Cancel
                } else {
                    Edit::Commit(d.last.clone())
                };
                common::apply_edit(cx, session, layer, attr, d.time, edit);
                self.drag = None;
            }
        }
    }
}
