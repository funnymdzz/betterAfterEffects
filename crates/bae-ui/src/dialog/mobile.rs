//! Bounded touch sheets. The sheet owns its viewport, not the desktop content
//! inside it: even a host that sets an explicit width cannot move the toolbar.

use super::*;
use crate::workbench::touch::{self, HIT};

pub(crate) fn viewport(ctx: &egui::Context) -> Rect {
    phone_layout::viewport(ctx.content_rect(), touch::ime_height())
}

pub(crate) fn style(ui: &mut Ui) {
    let style = ui.style_mut();
    style.wrap_mode = Some(egui::TextWrapMode::Wrap);
    style.spacing.item_spacing = vec2(8.0, 8.0);
    style.spacing.button_padding = vec2(10.0, 6.0);
    style.spacing.interact_size.y = HIT;
    for font in style.text_styles.values_mut() {
        font.size = font.size.max(15.0);
    }
}

pub(crate) fn panel(ctx: &egui::Context, id: Id, rect: Rect, add: impl FnOnce(&mut Ui)) {
    block_background(ctx, id);
    ctx.layer_painter(blocker_layer(id)).rect_filled(
        ctx.content_rect(),
        0.0,
        Color32::from_black_alpha(130),
    );
    let pass = ctx.cumulative_pass_nr();
    let fresh = ctx
        .data(|d| d.get_temp::<u64>(id.with("pass")))
        .is_none_or(|n| n + 1 < pass);
    ctx.data_mut(|d| d.insert_temp(id.with("pass"), pass));
    let layer = egui::Area::new(id)
        .order(Order::Foreground)
        .movable(false)
        .constrain(false)
        .fixed_pos(rect.min)
        .default_size(rect.size())
        .show(ctx, |ui| {
            ui.allocate_rect(rect, Sense::hover());
            ui.painter().rect_filled(rect, 0.0, touch::BG);
            let compact = rect.height() < 120.0;
            let bounds = rect.shrink2(vec2(12.0, if compact { 0.0 } else { 4.0 }));
            let mut body = ui.new_child(UiBuilder::new().max_rect(bounds));
            body.set_clip_rect(bounds);
            style(&mut body);
            if compact {
                // On a 96 pt strip above the IME, keep both the 48 pt toolbar
                // and one complete 48 pt input in view.
                body.spacing_mut().item_spacing.y = 0.0;
            }
            add(&mut body);
        })
        .response
        .layer_id;
    if fresh {
        ctx.move_to_top(blocker_layer(id));
        ctx.move_to_top(layer);
    }
    ctx.set_sublayer(blocker_layer(id), layer);
}

/// Follow an input when the keyboard opens or focus changes. Do not keep
/// snapping it back into view while the user is scrolling to another field.
pub(crate) fn reveal_input(ui: &Ui) {
    let key = ui.id().with("revealed-input");
    let focus = ui.memory(|m| m.focused());
    let state = (focus, touch::ime_height());
    if ui.data(|d| d.get_temp::<(Option<Id>, f32)>(key)) == Some(state) {
        return;
    }
    ui.data_mut(|d| d.insert_temp(key, state));
    if state.1 > 0.0
        && let Some(id) = focus
        && let Some(response) = ui.ctx().read_response(id)
        && response.layer_id == ui.layer_id()
    {
        response.scroll_to_me(Some(Align::Center));
    }
}

pub(crate) fn action(
    ui: &mut Ui,
    text: &str,
    width: f32,
    enabled: bool,
    primary: bool,
) -> egui::Response {
    let button = egui::Button::new(text).min_size(vec2(width, HIT));
    let button = if primary {
        button.fill(OK_FILL)
    } else {
        button
    };
    ui.add_enabled(enabled, button)
}

/// Width inside the sheet, even if a legacy dialog requested a wider UI.
pub(crate) fn width(ui: &Ui) -> f32 {
    ui.available_width().min(ui.clip_rect().width()).max(1.0)
}

pub(super) fn at_start(ui: &Ui) -> bool {
    (ui.cursor().left() - ui.max_rect().left()).abs() < 0.5
}

pub(crate) fn field(ui: &mut Ui, text: &str, label: &str, requested: f32) -> egui::Response {
    let width = if at_start(ui) {
        width(ui)
    } else {
        requested.max(92.0).min(ui.clip_rect().width())
    };
    ui.add(egui::Button::new(format!("{text}  ▾")).min_size(vec2(width, HIT)))
        .labeled_value(egui::WidgetType::ComboBox, label, text)
}

/// A dialog's standard buttons are emitted at the end of its contents. Reserve
/// their actual height on the next pass; custom rows stay in the scroll flow.
#[derive(Clone, Copy)]
struct Footer {
    bounds: Rect,
    height: f32,
}

pub(super) fn window(
    ctx: &egui::Context,
    id: Id,
    title: &str,
    close_button: bool,
    add: &mut dyn FnMut(&mut Ui),
) -> bool {
    let room = viewport(ctx);
    let size = vec2(room.width().min(620.0), room.height().min(720.0));
    let rect = Rect::from_center_size(room.center(), size);
    let mut closed = false;
    take_enter(ctx);
    if egui::Popup::is_any_open(ctx) && ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
        let pass = ctx.cumulative_pass_nr();
        ctx.data_mut(|d| d.insert_temp(menu_escape_id(), pass));
    }
    panel(ctx, id, rect, |ui| {
        ui.horizontal(|ui| {
            if close_button {
                closed = action(ui, "×", HIT, true, false)
                    .labeled(egui::WidgetType::Button, tr("Close Window"))
                    .clicked();
            }
            ui.add(egui::Label::new(egui::RichText::new(title).size(18.0).strong()).truncate());
        });
        let bounds = ui.available_rect_before_wrap();
        let key = id.with("touch-actions");
        let previous = ui.data(|d| d.get_temp::<f32>(key)).unwrap_or(0.0);
        let reserved = if previous > 0.0 && previous + HIT + 8.0 <= bounds.height() {
            previous + 8.0
        } else {
            0.0
        };
        ui.data_mut(|d| {
            d.insert_temp(
                key,
                Footer {
                    bounds,
                    height: 0.0,
                },
            )
        });
        // Custom host drawings can still ask for desktop dimensions. In that
        // case pan the drawing, never the title or the standard actions.
        egui::ScrollArea::both()
            .id_salt("touch-body")
            .auto_shrink([false, false])
            .min_scrolled_height(1.0)
            .max_height((bounds.height() - reserved).max(1.0))
            .show(ui, |ui| {
                ui.set_width(bounds.width().min(ui.available_width()));
                ui.spacing_mut().item_spacing.y = 8.0;
                add(ui);
                reveal_input(ui);
            });
        let next = ui.data_mut(|d| {
            let next = d.get_temp::<Footer>(key);
            d.remove::<Footer>(key);
            next.map_or(0.0, |f| f.height)
        });
        if previous != next {
            ui.data_mut(|d| d.insert_temp(key, next));
            ui.ctx().request_repaint();
        }
    });
    ctx.data_mut(|d| d.insert_temp(id.with("closed"), closed));
    !closed
}

pub(super) fn actions(ui: &mut Ui, enabled: bool, ok: &str, cancel: &str) -> Outcome {
    let key = ui.layer_id().id.with("touch-actions");
    let slot = ui
        .data(|d| d.get_temp::<Footer>(key))
        .filter(|f| f.height == 0.0);
    let mut available = slot.map_or_else(|| width(ui), |f| f.bounds.width());
    let font = egui::TextStyle::Button.resolve(ui.style());
    let longest = [ok, cancel]
        .into_iter()
        .map(|s| {
            ui.painter()
                .layout_no_wrap(s.to_owned(), font.clone(), Color32::WHITE)
                .size()
                .x
                + 26.0
        })
        .fold(0.0, f32::max);
    let room = slot.map_or(0.0, |s| s.bounds.height());
    let mut plan = phone_layout::Actions::new(available, room, longest, HIT);
    if !plan.pinned {
        // A preview checkbox or other sibling can precede an inline row.
        // Only a detached footer has the entire sheet to itself.
        available = width(ui);
        plan = phone_layout::Actions::new(available, 0.0, longest, HIT);
    }
    let height = plan.height;
    let mut outcome = Outcome::None;
    let mut draw = |ui: &mut Ui| {
        ui.spacing_mut().item_spacing = vec2(8.0, 8.0);
        if action(ui, cancel, plan.width, true, false).clicked() {
            outcome = Outcome::Cancel;
        }
        if action(ui, ok, plan.width, enabled, true).clicked() {
            outcome = Outcome::Ok;
        }
    };
    let layout = if plan.stacked {
        Layout::top_down(Align::Min)
    } else {
        Layout::left_to_right(Align::Center)
    };
    if let Some(mut slot) = slot.filter(|_| plan.pinned) {
        slot.height = height;
        ui.data_mut(|d| d.insert_temp(key, slot));
        let rect = slot.bounds.with_min_y(slot.bounds.bottom() - height);
        let mut footer = ui.new_child(UiBuilder::new().max_rect(rect).layout(layout));
        footer.set_clip_rect(rect);
        footer.painter().rect_filled(rect, 0, touch::BG);
        draw(&mut footer);
    } else {
        ui.allocate_ui_with_layout(vec2(available, height), layout, draw);
    }
    if outcome == Outcome::None {
        keys(ui.ctx(), enabled)
    } else {
        outcome
    }
}

pub(super) fn alert(ctx: &egui::Context, id: Id, alert: &Alert) -> Option<usize> {
    let mut chosen = alert.pressed(ctx);
    let room = viewport(ctx);
    let size = vec2(room.width().min(520.0), room.height().min(480.0));
    panel(ctx, id, Rect::from_center_size(room.center(), size), |ui| {
        let tone = match alert.kind {
            AlertKind::Warning => ALERT_WARNING,
            AlertKind::Error => ALERT_ERROR,
            AlertKind::Info => ALERT_RING,
        };
        egui::ScrollArea::vertical()
            .min_scrolled_height(1.0)
            .show(ui, |ui| {
                ui.add_space(8.0);
                ui.label(
                    egui::RichText::new(&alert.title)
                        .size(18.0)
                        .strong()
                        .color(tone),
                );
                ui.label(&alert.message);
                ui.separator();
                for i in alert.order() {
                    let b = &alert.buttons[i];
                    if action(ui, &b.label, ui.available_width(), true, b.default).clicked() {
                        chosen = Some(i);
                    }
                }
            });
    });
    chosen
}

/// All three selector APIs share the same popup. Keep the source index:
/// dialog separators don't count, while ordinary widget separators do.
pub(crate) struct Entry<'a> {
    pub index: usize,
    pub text: Option<&'a str>,
    pub enabled: bool,
    pub source: Option<&'static str>,
}

pub(crate) fn choices<'a>(
    ui: &mut Ui,
    selected: Option<usize>,
    entries: impl Iterator<Item = Entry<'a>>,
) -> Option<usize> {
    let screen = viewport(ui.ctx());
    style(ui);
    ui.spacing_mut().item_spacing.y = 4.0;
    let mut room = screen.height() - 48.0;
    // A long list can cover most of the surface. Don't require the user to
    // find a sliver of backdrop or a hardware key to dismiss it.
    if room >= HIT * 2.0 + 4.0 {
        let width = ui.available_width();
        if action(ui, tr("Cancel"), width, true, false).clicked() {
            ui.close();
            return None;
        }
        room -= HIT + 4.0;
    }
    let key = ui.id().with("choices-pass");
    let pass = ui.ctx().cumulative_pass_nr();
    let opened = ui
        .data(|d| d.get_temp::<u64>(key))
        .is_none_or(|n| n + 1 < pass);
    ui.data_mut(|d| d.insert_temp(key, pass));
    let mut picked = None;
    egui::ScrollArea::vertical()
        .max_height(room.max(HIT))
        .min_scrolled_height(1.0)
        .auto_shrink([false, true])
        .show(ui, |ui| {
            for entry in entries {
                let Some(text) = entry.text else {
                    ui.separator();
                    continue;
                };
                let button = egui::Button::new(text)
                    .selected(selected == Some(entry.index))
                    .min_size(vec2(ui.available_width(), HIT));
                let row = ui.add_enabled(entry.enabled, button);
                if opened && selected == Some(entry.index) {
                    ui.scroll_to_rect_animation(
                        row.rect,
                        Some(Align::Center),
                        egui::style::ScrollAnimation::none(),
                    );
                }
                if let Some(class) = entry.source {
                    crate::a11y::value_source(&row, class);
                }
                if row.clicked() {
                    picked = Some(entry.index);
                }
            }
        });
    picked
}

pub(crate) fn picker<'a>(
    button: &egui::Response,
    id: Id,
    selected: Option<usize>,
    entries: impl Iterator<Item = Entry<'a>>,
) -> Option<usize> {
    let room = viewport(&button.ctx);
    let width = (room.width() - 24.0).clamp(1.0, 480.0);
    let top = pos2(room.center().x - width * 0.5, room.top() + 10.0);
    let mut picked = None;
    egui::Popup::menu(button)
        .id(id)
        .anchor(Rect::from_min_size(top, Vec2::ZERO))
        .align(egui::emath::RectAlign::BOTTOM_START)
        .align_alternatives(&[])
        .width(width)
        .gap(0.0)
        .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
        .show(|ui| {
            ui.set_width((width - 20.0).max(1.0));
            picked = choices(ui, selected, entries);
        });
    if picked.is_some() {
        egui::Popup::close_id(&button.ctx, id);
    }
    picked
}
