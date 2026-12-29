//! Android presentation for the existing workbench. Nothing here is a saved dock
//! layout. In particular opening a queue or a tool never rearranges desktop tabs.

use super::*;
use egui::{Align2, Color32, FontId, Response, Sense, Stroke, UiBuilder, Vec2};
use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, AtomicI32, AtomicU8, Ordering};

pub const BAR: f32 = 52.0;
pub const HIT: f32 = 48.0;
pub const BG: Color32 = Color32::from_rgb(20, 21, 25);
pub const WELL: Color32 = Color32::from_rgb(16, 17, 21);
pub const FIELD: Color32 = Color32::from_rgb(47, 50, 56);
pub const LINE: Color32 = Color32::from_rgb(54, 57, 64);
pub const BLUE: Color32 = Color32::from_rgb(7, 134, 237);
pub const INK: Color32 = Color32::from_rgb(245, 246, 250);
pub const DIM: Color32 = Color32::from_rgb(172, 177, 190);

static SCREEN: OnceLock<(bool, f32)> = OnceLock::new();
static MODE: AtomicU8 = AtomicU8::new(0);
static KEYBOARD: AtomicI32 = AtomicI32::new(0);
static NUMERIC: AtomicBool = AtomicBool::new(false);

fn settings_path() -> Option<std::path::PathBuf> {
    std::env::var_os("BAE_HOME").map(|p| std::path::PathBuf::from(p).join("interface-mode"))
}

/// Initialize once, before the keyboard or multi-window resizing changes the
/// shortest edge. Auto follows Android's 600 dp tablet breakpoint.
pub fn init(shortest: f32, classic_zoom: f32) -> f32 {
    SCREEN.get_or_init(|| {
        let setting = settings_path().and_then(|path| std::fs::read_to_string(path).ok());
        let mode = match setting.as_deref() {
            Some("touch") => 1,
            Some("classic") => 2,
            _ => 0,
        };
        MODE.store(mode, Ordering::Relaxed);
        (shortest < 600.0, classic_zoom)
    });
    zoom()
}

pub fn enabled() -> bool {
    match MODE.load(Ordering::Relaxed) {
        1 => true,
        2 => false,
        _ => SCREEN.get().is_some_and(|s| s.0),
    }
}

fn zoom() -> f32 {
    if enabled() {
        1.0
    } else {
        SCREEN.get().map_or(1.0, |s| s.1)
    }
}

/// Short bilingual labels scoped to this UI, without overriding shared menu
/// translations such as the Project panel's title.
pub fn label(en: &'static str, zh: &'static str) -> &'static str {
    if crate::i18n::lang() == crate::i18n::Lang::En {
        en
    } else {
        zh
    }
}

pub fn mode_picker(ui: &mut Ui) {
    for (id, (name, title)) in [
        ("auto", label("Automatic", "自动")),
        ("touch", label("Touch UI", "触控界面")),
        ("classic", label("Classic UI", "经典界面")),
    ]
    .into_iter()
    .enumerate()
    {
        let selected = MODE.load(Ordering::Relaxed) == id as u8;
        if ui
            .add(
                egui::Button::new(title)
                    .selected(selected)
                    .min_size(vec2(132.0, HIT)),
            )
            .clicked()
        {
            MODE.store(id as u8, Ordering::Relaxed);
            if let Some(path) = settings_path()
                && let Err(error) = std::fs::write(path, name)
            {
                tracing::warn!(%error, "cannot save Android interface mode");
            }
            ui.ctx().set_zoom_factor(zoom());
            ui.close();
        }
    }
}

pub fn set_ime_height(height: i32) -> bool {
    let height = height.max(0);
    KEYBOARD.swap(height, Ordering::Relaxed) != height
}

pub fn ime_height() -> f32 {
    KEYBOARD.load(Ordering::Relaxed) as f32
}

pub fn numeric_field() {
    NUMERIC.store(true, Ordering::Relaxed);
}

pub fn take_numeric_field() -> bool {
    NUMERIC.swap(false, Ordering::Relaxed)
}

pub fn region(ui: &mut Ui, name: &str, rect: Rect) -> Ui {
    let mut child = ui.new_child(UiBuilder::new().id_salt(name).max_rect(rect));
    child.set_clip_rect(ui.clip_rect().intersect(rect));
    child.spacing_mut().item_spacing = Vec2::ZERO;
    child
}

pub fn text(ui: &Ui, rect: Rect, title: &str, size: f32, ink: Color32) {
    ui.painter().with_clip_rect(rect).text(
        rect.left_center() + vec2(8.0, 0.0),
        Align2::LEFT_CENTER,
        title,
        FontId::proportional(size),
        ink,
    );
}

pub fn hit(ui: &Ui, rect: Rect, key: &str, title: &str) -> Response {
    let r = ui
        .interact(rect, ui.id().with(key), Sense::click())
        .labeled(egui::WidgetType::Button, title);
    if r.is_pointer_button_down_on() {
        ui.painter()
            .rect_filled(rect.shrink(2.0), 6.0, Color32::from_white_alpha(32));
    }
    r
}

pub fn icon(ui: &Ui, rect: Rect, glyph: Icon, title: &str, ink: Color32) -> Response {
    let r = hit(ui, rect, title, title);
    icons::paint(
        ui.painter(),
        Rect::from_center_size(rect.center(), Vec2::splat(23.0)),
        glyph,
        ink,
    );
    r
}

pub fn expand_button(ui: &Ui, rect: Rect, canvas: bool) {
    let which = if canvas { 1_u8 } else { 2 };
    let active = expanded(ui.ctx()) == which;
    let name = if active {
        label("Split view", "分屏")
    } else {
        label("Full screen", "全屏")
    };
    if hit(ui, rect, "expand", name).clicked() {
        set_expanded(ui.ctx(), if active { 0 } else { which });
    }
    for x in [-1.0, 1.0] {
        for y in [-1.0, 1.0] {
            let p = rect.center() + vec2(x, y) * if active { 4.0 } else { 10.0 };
            let length = if active { 6.0 } else { -6.0 };
            ui.painter()
                .line_segment([p, p + vec2(x * length, 0.0)], Stroke::new(2.0, INK));
            ui.painter()
                .line_segment([p, p + vec2(0.0, y * length)], Stroke::new(2.0, INK));
        }
    }
}

fn expanded(ctx: &Context) -> u8 {
    ctx.data(|d| d.get_temp(egui::Id::new("touch.expand")).unwrap_or(0))
}

fn set_expanded(ctx: &Context, mode: u8) {
    ctx.data_mut(|d| d.insert_temp(egui::Id::new("touch.expand"), mode));
    ctx.request_repaint();
}

pub(super) struct View {
    pub(super) focus: PanelId,
    page: PanelId,
    reveal: bool,
}

impl Default for View {
    fn default() -> Self {
        Self {
            focus: PanelId::new("timeline"),
            page: PanelId::new("timeline"),
            reveal: false,
        }
    }
}

impl View {
    pub(super) fn open(&mut self, id: PanelId) {
        if id.kind() != "composition" {
            self.page = id.clone();
        }
        self.focus = id;
        self.reveal = true;
    }

    pub(super) fn back(&mut self, ctx: &Context) {
        if !egui::Popup::is_any_open(ctx)
            && !ctx.text_edit_focused()
            && (expanded(ctx) != 0 || self.page.kind() != "timeline")
            && ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, Key::Escape))
        {
            if expanded(ctx) != 0 {
                set_expanded(ctx, 0);
            } else {
                self.open(PanelId::new("timeline"));
            }
        }
    }

    fn tabs(&mut self, ui: &Ui, bar: Rect) {
        ui.painter().rect_filled(bar, 0.0, BG);
        ui.painter()
            .hline(bar.x_range(), bar.top(), Stroke::new(1.0, LINE));
        let width = bar.width() / 4.0;
        for (idx, (page, glyph, title)) in [
            ("timeline", Icon::Composition, label("Layers", "图层")),
            (
                "properties",
                Icon::KeyframeOutline,
                label("Properties", "属性"),
            ),
            ("effects", Icon::Fx, label("Effects", "效果")),
            ("project", Icon::Folder, label("Media", "素材")),
        ]
        .into_iter()
        .enumerate()
        {
            let r = Rect::from_min_size(
                bar.min + vec2(width * idx as f32, 0.0),
                vec2(width, bar.height()),
            );
            let selected = self.page.kind() == page
                || (page == "effects" && self.page.kind() == "effect_controls");
            let ink = if selected { BLUE } else { INK };
            if hit(ui, r, page, title).clicked() {
                self.open(PanelId::new(page));
                set_expanded(ui.ctx(), 0);
            }
            let font = FontId::proportional(if width < 90.0 { 14.0 } else { 16.0 });
            let galley = ui.painter().layout_no_wrap(title.to_owned(), font, ink);
            let has_icon = width >= galley.size().x + 38.0;
            let center = r.center() + vec2(if has_icon { 13.0 } else { 0.0 }, 0.0);
            if has_icon {
                let c = center - vec2(galley.size().x * 0.5 + 17.0, 0.0);
                icons::paint(
                    ui.painter(),
                    Rect::from_center_size(c, Vec2::splat(20.0)),
                    glyph,
                    ink,
                );
            }
            ui.painter()
                .with_clip_rect(r)
                .galley(center - galley.size() * 0.5, galley, ink);
            if selected {
                ui.painter().hline(
                    r.shrink(8.0).x_range(),
                    r.bottom() - 3.0,
                    Stroke::new(3.0, BLUE),
                );
            }
        }
    }
}

impl Workbench {
    pub(super) fn touch_ui(&mut self, ui: &mut Ui, cx: &WorkbenchContext<'_>, modal: bool) {
        let mut full = ui.max_rect();
        ui.painter().rect_filled(full, 0.0, BG);
        full.max.y = (full.bottom() - ime_height()).max(full.top() + 80.0);
        let mut root = region(ui, "phone", full);
        if modal {
            root.disable();
        }
        let ui = &mut root;
        ui.spacing_mut().scroll.bar_width = 8.0;
        ui.spacing_mut().scroll.handle_min_length = 36.0;
        if std::mem::take(&mut self.touch.reveal) {
            set_expanded(ui.ctx(), 0);
        }
        let mode = expanded(ui.ctx());
        let mut picture = full;
        let mut page = full;
        let mut show_picture = mode != 2 && self.touch.page.kind() != "render_queue";
        if mode == 0 && show_picture {
            if full.width() >= 540.0 {
                picture.max.x = full.left() + (full.width() * 0.445).round();
                page.min.x = picture.right() + 1.0;
                ui.painter()
                    .vline(picture.right(), full.y_range(), Stroke::new(1.0, LINE));
            } else if full.height() > 380.0 {
                picture.max.y = full.top() + full.height() * 0.42;
                page.min.y = picture.bottom() + 1.0;
            } else {
                show_picture = false;
            }
        }
        if mode != 1 {
            let tabs = Rect::from_min_max(pos2(page.left(), page.bottom() - BAR), page.max);
            page.max.y = tabs.top();
            self.touch.tabs(ui, tabs);
        }
        if let Some(at) = ui.input(|i| i.pointer.press_origin().filter(|_| i.pointer.any_pressed()))
        {
            self.touch.focus = if show_picture && picture.contains(at) {
                PanelId::new("composition")
            } else {
                self.touch.page.clone()
            };
        }
        let kinds = self.kinds.snapshot();
        let mut host = Host {
            dismissed_coachmarks: None,
            save_requested: &mut self.save_requested,
            panels: &mut self.panels,
            kinds: &kinds,
            saved: &mut self.state.panels,
            cx,
            requests: &mut self.requests,
            focused: Some(self.touch.focus.clone()),
        };
        if show_picture {
            let mut canvas = region(ui, "touch-canvas", picture);
            host.ui(&mut canvas, &PanelId::new("composition"));
        }
        if mode != 1 && page.is_positive() {
            let id = &self.touch.page;
            let mut contents = region(ui, id.as_str(), page);
            host.ui(&mut contents, id);
        }
    }
}
