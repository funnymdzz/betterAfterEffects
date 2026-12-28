//! Android presentation only. Keep the saved dock and all panel instances intact.
use super::*;
use std::sync::atomic::{AtomicBool, AtomicI32, Ordering};
use std::sync::{Once, OnceLock};

static CLASSIC_ZOOM: OnceLock<f32> = OnceLock::new();
static STRINGS: Once = Once::new();
static IME_HEIGHT: AtomicI32 = AtomicI32::new(0);
static NUMERIC_INPUT: AtomicBool = AtomicBool::new(false);

/// Marks that the field drawn this frame wants the on-screen number keypad.
pub fn set_numeric_field() {
    NUMERIC_INPUT.store(true, Ordering::Relaxed);
}

/// What the frame drew last: true while a numeric field is being edited.
pub fn take_numeric_field() -> bool {
    NUMERIC_INPUT.swap(false, Ordering::Relaxed)
}

/// Height of Android's on-screen keyboard in logical pixels, set from the activity.
pub fn set_ime(height: i32) {
    IME_HEIGHT.store(height.max(0), Ordering::Relaxed);
}

/// The part of the window the on-screen keyboard covers, in logical pixels.
pub fn ime_inset() -> f32 {
    IME_HEIGHT.load(Ordering::Relaxed) as f32
}

/// Solid finger-sized scroll bars: they take their own gutter instead of
/// floating over card text, and give every scrollable phone panel a visible
/// handle as well as drag-to-scroll.
pub fn style_scroll(ui: &mut Ui) {
    ui.spacing_mut().scroll.floating = false;
    ui.spacing_mut().scroll.bar_width = 10.0;
    ui.spacing_mut().scroll.handle_min_length = 36.0;
    ui.spacing_mut().scroll.bar_inner_margin = 6.0;
    ui.spacing_mut().scroll.bar_outer_margin = 2.0;
}

/// Called once when the Android window obtains its density.
pub fn init(zoom: f32) {
    let _ = CLASSIC_ZOOM.set(zoom);
    STRINGS.call_once(|| {
        crate::i18n::register(&[(
            "Select a layer in the timeline to edit its properties.",
            "在时间线中选择图层，即可在这里调整属性。",
        ), (
            "Apply selected effect",
            "应用所选效果",
        ), (
            "Double-tap an effect to apply it.",
            "双击效果即可应用到所选图层。",
        )]);
    });
}

// Short phone labels must not override the desktop menu's translations.
fn phone_label(en: &str) -> &str {
    if crate::i18n::lang() != crate::i18n::Lang::En {
        const LABELS: &[(&str, &str)] = &[
            ("Classic UI", "经典界面"), ("Touch UI", "触控界面"),
            ("Canvas", "画布"), ("Media", "项目"), ("Tracks", "时间线"),
            ("Adjust", "属性"), ("FX", "效果"), ("FX Edit", "效果控件"),
            ("Expand", "展开"), ("Split view", "分屏"), ("Play/Stop", "播放/停"),
            ("+ Comp", "新建合成"), ("+ Media", "导入"),
            ("Edit tools", "编辑"), ("New layer", "新建图层"), ("Layer edits", "剪辑"),
            ("Keyframes", "关键帧"), ("Back", "返回"), ("Fit canvas", "适配画布"),
            ("Text", "文本"), ("Solid", "纯色"), ("Shape", "形状"), ("Null", "空对象"),
            ("Light", "灯光"), ("Camera", "摄像机"), ("Adjustment", "调整图层"),
            ("Duplicate", "复制图层"), ("Split layer", "拆分图层"),
            ("Trim start", "裁剪入点"), ("Trim end", "裁剪出点"),
            ("To start", "到开头"), ("To end", "到末尾"),
            ("Prev key", "上一关键帧"), ("Next key", "下一关键帧"),
            ("+ Position", "+ 位置"), ("+ Scale", "+ 缩放"), ("+ Rotation", "+ 旋转"),
            ("+ Opacity", "+ 不透明度"), ("+ Anchor", "+ 锚点"), ("Easy Ease", "缓动"),
            ("Fit", "适配"), ("Undo", "撤销"), ("Redo", "重做"), ("Save", "保存"),
            ("Prev frame", "上一帧"), ("Next frame", "下一帧"),
            ("Layer up", "上移图层"), ("Layer down", "下移图层"),
        ];
        if let Some((_, text)) = LABELS.iter().find(|(key, _)| *key == en) {
            return text;
        }
    }
    tr(en)
}

fn classic_id() -> egui::Id { egui::Id::new("bae.classic") }

/// Session-only override: launching the app always returns to touch mode.
pub fn enabled(ctx: &Context) -> bool {
    !ctx.data(|d| d.get_temp::<bool>(classic_id()).unwrap_or_default())
}

/// Remains available even when the desktop dock is maximized.
pub fn switch(ui: &mut Ui) {
    let touch = enabled(ui.ctx());
    let label = if touch { "Classic UI" } else { "Touch UI" };
    if ui.button(phone_label(label)).clicked() {
        ui.ctx().data_mut(|d| d.insert_temp(classic_id(), touch));
        ui.ctx().set_zoom_factor(if touch { CLASSIC_ZOOM.get().copied().unwrap_or(0.6) } else { 1.0 });
    }
}

#[derive(Clone, Copy)]
struct View {
    panel: &'static str,
    expanded: bool,
}

const TABS: [(&str, &str); 5] = [
    ("composition", "Canvas"), ("project", "Media"), ("timeline", "Tracks"),
    ("properties", "Adjust"), ("effects", "FX"),
];

fn key(ui: &mut Ui, label: &str, width: f32, active: bool) -> bool {
    let text = egui::RichText::new(phone_label(label)).size(14.0);
    ui.add(egui::Button::new(text).selected(active).min_size(vec2(width, 48.0))).clicked()
}

// A single page replaces the editing area, never the navigation strip. Closing a
// page consumes the tap; the underlying timeline is not hit-tested that frame.
fn edit_page(ui: &mut Ui, rect: Rect, tab: &mut usize, modal: bool) -> Option<Invocation> {
    let mut page = ui.new_child(egui::UiBuilder::new().id_salt("touch-tools").max_rect(rect));
    page.set_clip_rect(rect.intersect(ui.clip_rect()));
    page.spacing_mut().item_spacing = vec2(4.0, 4.0);
    page.spacing_mut().button_padding.x = 2.0;
    if modal { page.disable(); }
    page.horizontal(|ui| {
        for (index, title) in ["New layer", "Layer edits", "Keyframes"].into_iter().enumerate() {
            if key(ui, title, ((rect.width() - 8.0) / 3.0).floor(), index == *tab) {
                *tab = index;
            }
        }
    });
    let commands: &[(&str, &str)] = match *tab {
        0 => &[
            ("Text", "text"), ("Shape", "shape"), ("Solid", "solid"), ("Null", "null"),
            ("Adjustment", "adjustment"), ("Light", "light"), ("Camera", "camera"),
            ("+ Comp", "motion.new_comp"),
        ],
        1 => &[
            ("Duplicate", "motion.duplicate"), ("Split layer", "motion.split"),
            ("Layer up", "@order_forward"), ("Layer down", "@order_backward"),
            ("Trim start", "motion.trim_in"), ("Trim end", "motion.trim_out"),
            ("To start", "motion.go_start"), ("To end", "motion.go_end"),
            ("Fit canvas", "motion.viewer.fit_up_to_100"), ("+ Media", "motion.file.import_file"),
        ],
        _ => &[
            ("Prev key", "motion.prev_key"), ("Next key", "motion.next_key"),
            ("+ Position", "transform:position"), ("+ Scale", "transform:scale"),
            ("+ Rotation", "transform:rotation"), ("+ Opacity", "transform:opacity"),
            ("+ Anchor", "transform:anchor_point"), ("Easy Ease", "motion.ease"),
        ],
    };
    let mut choice = None;
    egui::ScrollArea::vertical().id_salt(("tool-list", *tab)).show(&mut page, |ui| {
        let cols = if rect.width() >= 500.0 { 4 } else { 2 };
        let width = ((ui.available_width() + 4.0) / cols as f32).floor() - 4.0;
        for row in commands.chunks(cols) {
            ui.horizontal(|ui| {
                for &(label, value) in row {
                    if key(ui, label, width, false) {
                        use serde_json::json;
                        choice = Some(match value {
                            "motion.ease" => Invocation::with_params(value, json!({"mode":"easy_ease"})),
                            "@order_forward" => Invocation::with_params("motion.order", json!({"to":"forward"})),
                            "@order_backward" => Invocation::with_params("motion.order", json!({"to":"backward"})),
                            v if v.starts_with("motion.") => Invocation::new(v),
                            // Add and reveal, never toggle off an existing key on a second tap.
                            v if v.starts_with("transform:") => Invocation::with_params(
                                "motion.toggle_key", json!({"attr":v, "only":true}),
                            ),
                            kind => Invocation::with_params("motion.new_layer", json!({"kind":kind})),
                        });
                    }
                }
            });
        }
    });
    choice
}

impl Workbench {
    pub(super) fn touch_ui(&mut self, ui: &mut Ui, cx: &WorkbenchContext<'_>, modal: bool) {
        style_scroll(ui);
        let id = egui::Id::new("bae.touch.view");
        let mut view = ui.ctx().data(|d| d.get_temp::<View>(id)).unwrap_or(View {
            panel: "timeline", expanded: false,
        });
        let full = ui.max_rect();
        let tools_id = id.with("tools");
        let (mut tools, mut tab) = ui.ctx().data(|d| {
            d.get_temp::<(bool, usize)>(tools_id).unwrap_or_default()
        });
        // Hardware Back closes the innermost touch panel. Leave keys to dialogs
        // and popups while one of them owns the screen.
        let back = !modal && ui.input(|i| i.key_pressed(Key::Escape));
        if back && (tools || view.expanded) {
            ui.input_mut(|i| {
                i.consume_key(egui::Modifiers::NONE, Key::Escape);
            });
            if tools {
                tools = false;
            } else {
                view.expanded = false;
                if view.panel == "composition" {
                    view.panel = "timeline";
                }
            }
        }
        let mut full = full;
        let ime = ime_inset();
        let keyboard = ime > 0.5;
        if keyboard {
            full.max.y = (full.max.y - ime).max(full.top() + 140.0);
        }
        let bar_h = if keyboard { 50.0 } else { 102.0 };
        let mut body = full;
        if body.height() <= bar_h {
            return;
        }
        body.max.y -= bar_h;
        let bar = Rect::from_min_max(body.left_bottom(), full.max);
        ui.painter().rect_filled(bar, 0.0, color::PANEL);
        // Two fixed rows, each with its own rect: the quick commands can never
        // push the tabs off the bar or paint over them.
        let tabs_rect = Rect::from_min_size(
            pos2(bar.left(), bar.bottom() - 50.0),
            vec2(bar.width(), 50.0),
        );
        if !keyboard {
            let quick_rect = Rect::from_min_max(bar.min, pos2(bar.max.x, tabs_rect.top() - 2.0));
            let mut quick = ui.new_child(
                egui::UiBuilder::new().id_salt("touch-quick").max_rect(quick_rect),
            );
            quick.spacing_mut().item_spacing = vec2(2.0, 0.0);
            quick.spacing_mut().button_padding.x = 3.0;
            if modal {
                quick.disable();
            }
            quick.horizontal(|ui| {
                // Keep the tools toggle within reach even after scrolling to the frame keys.
                if key(ui, if tools { "Back" } else { "Edit tools" }, 56.0, tools) {
                    tools = !tools;
                }
                egui::ScrollArea::horizontal()
                    .id_salt("commands")
                    .max_height(quick_rect.height())
                    .scroll_bar_visibility(
                        egui::containers::scroll_area::ScrollBarVisibility::AlwaysHidden,
                    )
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            let label = if view.expanded { "Split view" } else { "Expand" };
                            if key(ui, label, 62.0, view.expanded) {
                                tools = false;
                                if view.panel == "composition" {
                                    view.panel = "timeline";
                                }
                                view.expanded = !view.expanded;
                            }
                            for (label, action) in [
                                ("Play/Stop", "motion.play"),
                                ("Undo", ids::UNDO),
                                ("Redo", ids::REDO),
                                ("Save", ids::SAVE),
                                ("Fit canvas", "motion.viewer.fit_up_to_100"),
                                ("+ Comp", "motion.new_comp"),
                                ("+ Media", "motion.file.import_file"),
                            ] {
                                if key(ui, label, 52.0, false) {
                                    self.requests.invocations.push(Invocation::new(action));
                                }
                            }
                            for (label, frames) in [("Prev frame", -1), ("Next frame", 1)] {
                                if key(ui, label, 62.0, false) {
                                    self.requests.invocations.push(Invocation::with_params(
                                        "motion.step",
                                        serde_json::json!({ "frames": frames }),
                                    ));
                                }
                            }
                            if key(ui, "FX Edit", 64.0, view.panel == "effect_controls") {
                                tools = false;
                                view = View { panel: "effect_controls", expanded: false };
                            }
                        });
                    });
            });
        }
        let mut tabs = ui.new_child(
            egui::UiBuilder::new().id_salt("touch-tabs").max_rect(tabs_rect),
        );
        tabs.spacing_mut().item_spacing = vec2(2.0, 0.0);
        tabs.spacing_mut().button_padding.x = 3.0;
        if modal {
            tabs.disable();
        }
        tabs.horizontal(|ui| {
            let width = ((tabs_rect.width() - 8.0) / 5.0).floor();
            for (panel, label) in TABS {
                let active =
                    view.panel == panel || (panel == "effects" && view.panel == "effect_controls");
                if key(ui, label, width, active) {
                    tools = false;
                    view = View { panel, expanded: panel == "composition" };
                }
            }
        });
        let showing_tools = tools;
        let mut preview = None;
        if showing_tools && body.height() >= 420.0 {
            let mut canvas = body;
            body.min.y = body.bottom() - 272.0;
            canvas.max.y = body.top() - 2.0;
            preview = Some(canvas);
        }
        if tools && let Some(inv) = edit_page(ui, body, &mut tab, modal) {
            tools = false;
            view = View { panel: "timeline", expanded: false };
            self.requests.invocations.push(inv);
            ui.ctx().request_repaint();
        }
        ui.ctx().data_mut(|d| {
            d.insert_temp(id, view);
            d.insert_temp(tools_id, (tools, tab));
        });
        self.touch_focus = Some(PanelId::new(view.panel));

        let kinds = self.kinds.snapshot();
        let mut host = Host {
            dismissed_coachmarks: None,
            save_requested: &mut self.save_requested,
            panels: &mut self.panels,
            kinds: &kinds,
            saved: &mut self.state.panels,
            cx,
            requests: &mut self.requests,
            focused: Some(PanelId::new(view.panel)),
        };
        let mut draw = |name: &str, rect: Rect| {
            ui.painter().rect_filled(rect, 0.0, color::PANEL);
            let mut page = ui.new_child(egui::UiBuilder::new().id_salt(name).max_rect(rect));
            page.set_clip_rect(rect.intersect(ui.clip_rect()));
            if name == "effects" {
                page.spacing_mut().interact_size.y = 36.0;
                page.spacing_mut().button_padding = vec2(8.0, 6.0);
            }
            let panel_id = PanelId::new(name);
            if name == "properties" {
                egui::ScrollArea::vertical()
                    .id_salt("touch-properties")
                    .auto_shrink([false, false])
                    .show(&mut page, |ui| {
                        host.ui(ui, &panel_id);
                        ui.add_space(18.0);
                    });
            } else {
                host.ui(&mut page, &panel_id);
            }
            if name == "composition"
                && !modal
                && let Some(inv) = canvas_overlay(ui.ctx(), rect)
            {
                host.requests.invocations.push(inv);
            }
        };
        if showing_tools {
            if let Some(canvas) = preview {
                draw("composition", canvas);
            }
            return;
        }
        if !view.expanded && (body.width() >= 540.0 || body.height() >= 320.0) {
            let mut canvas = body;
            if body.width() > body.height() && body.width() >= 540.0 {
                canvas.max.x = body.left() + body.width() * 0.40;
                body.min.x = canvas.right() + 2.0;
            } else {
                canvas.max.y = body.top() + (body.height() * 0.44).min(body.width() * 0.85);
                body.min.y = canvas.bottom() + 2.0;
            }
            draw("composition", canvas);
        }
        draw(view.panel, body);
    }
}

/// Large thumb targets for zooming and fitting the canvas, drawn above the
/// composition panel without touching the desktop viewer's own controls.
fn canvas_overlay(ctx: &Context, rect: Rect) -> Option<Invocation> {
    if rect.width() < 120.0 || rect.height() < 130.0 {
        return None;
    }
    let mut clicked = None;
    egui::Area::new(egui::Id::new("bae.touch.canvas.controls"))
        .order(egui::Order::Foreground)
        .fixed_pos(pos2(rect.right() - 50.0, rect.top() + 6.0))
        .show(ctx, |ui| {
            ui.spacing_mut().item_spacing = vec2(4.0, 4.0);
            for (label, action) in [
                ("+", "motion.viewer.zoom_in_resize"),
                ("Fit", "motion.viewer.fit_up_to_100"),
                ("−", "motion.viewer.zoom_out_resize"),
            ] {
                let text = egui::RichText::new(if label == "Fit" {
                    phone_label(label)
                } else {
                    label
                })
                .size(16.0);
                if ui
                    .add(egui::Button::new(text).min_size(vec2(44.0, 42.0)))
                    .clicked()
                {
                    clicked = Some(Invocation::new(action));
                }
            }
        });
    clicked
}
