//! Android presentation only. Keep the saved dock and all panel instances intact.
use super::*;
use std::sync::OnceLock;

static CLASSIC_ZOOM: OnceLock<f32> = OnceLock::new();

/// Called once when the Android window obtains its density.
pub fn init(zoom: f32) {
    CLASSIC_ZOOM.get_or_init(|| {
        crate::i18n::register(&[
            ("Classic UI", "经典界面"), ("Touch UI", "触控界面"),
            ("Canvas", "画布"), ("Media", "项目"), ("Tracks", "时间线"),
            ("Adjust", "属性"), ("FX", "效果"), ("FX Edit", "效果控件"),
            ("Expand", "展开"), ("Split view", "分屏"), ("Play/Stop", "播放/停"),
            ("+ Comp", "新建合成"), ("+ Media", "导入"),
        ]);
        zoom
    });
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
    if ui.button(tr(label)).clicked() {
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
    let text = egui::RichText::new(tr(label)).size(14.0);
    ui.add(egui::Button::new(text).selected(active).min_size(vec2(width, 48.0))).clicked()
}

impl Workbench {
    pub(super) fn touch_ui(&mut self, ui: &mut Ui, cx: &WorkbenchContext<'_>, modal: bool) {
        let id = egui::Id::new("bae.touch.view");
        let mut view = ui.ctx().data(|d| d.get_temp::<View>(id)).unwrap_or(View {
            panel: "timeline", expanded: false,
        });
        let full = ui.max_rect();
        let mut body = full;
        body.max.y -= 102.0;
        let bar = Rect::from_min_max(body.left_bottom(), full.max);
        ui.painter().rect_filled(bar, 0.0, color::PANEL);
        let mut nav = ui.new_child(egui::UiBuilder::new().id_salt("touch-nav").max_rect(bar));
        nav.spacing_mut().item_spacing = vec2(2.0, 2.0);
        nav.spacing_mut().button_padding.x = 3.0;
        if modal { nav.disable(); }
        egui::ScrollArea::horizontal().id_salt("commands").max_height(50.0).show(&mut nav, |ui| {
            ui.horizontal(|ui| {
                let label = if view.expanded { "Split view" } else { "Expand" };
                if key(ui, label, 62.0, view.expanded) {
                    if view.panel == "composition" { view.panel = "timeline"; }
                    view.expanded = !view.expanded;
                }
                for (label, action) in [
                    ("Play/Stop", "motion.play"), ("Undo", ids::UNDO), ("Redo", ids::REDO),
                    ("Save", ids::SAVE), ("+ Comp", "motion.new_comp"),
                    ("+ Media", "motion.file.import_file"),
                ] {
                    if key(ui, label, 52.0, false) {
                        self.requests.invocations.push(Invocation::new(action));
                    }
                }
                for (label, frames) in [("-1f", -1), ("+1f", 1)] {
                    if key(ui, label, 52.0, false) {
                        self.requests.invocations.push(Invocation::with_params(
                            "motion.step", serde_json::json!({ "frames": frames }),
                        ));
                    }
                }
                if key(ui, "FX Edit", 64.0, view.panel == "effect_controls") {
                    view = View { panel: "effect_controls", expanded: false };
                }
            });
        });
        nav.horizontal(|ui| {
            let width = ((bar.width() - 8.0) / 5.0).floor();
            for (panel, label) in TABS {
                let active = view.panel == panel || (panel == "effects" && view.panel == "effect_controls");
                if key(ui, label, width, active) {
                    view = View { panel, expanded: panel == "composition" };
                }
            }
        });
        ui.ctx().data_mut(|d| d.insert_temp(id, view));
        if body.height() < 1.0 { return; }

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
            host.ui(&mut page, &PanelId::new(name));
        };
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
