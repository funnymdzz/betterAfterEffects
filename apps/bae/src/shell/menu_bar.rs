//! The menu bar drawn in the window on Android.
//!
//! `menu::AppMenu` keeps the whole menu bar as muda items on every platform: titles, check
//! marks, what is greyed. On Android muda draws nothing, so this draws those same items with
//! egui; a click goes the way of a native menu's (`UserEvent::Menu`). The keys
//! need nothing here: no native menu takes them, so they reach the UI's keymap.

use bae_ui::workbench::touch::{self, label};
use bae_ui::{Icon, Invocation, action::ids};
use egui::{Align2, FontId, Rect, Stroke, Vec2, pos2, vec2};
use egui::{Button, ScrollArea, Ui, UiBuilder};
use muda::{MenuId, MenuItemKind};

use super::menu::AppMenu;

/// Draws the bar at the top of `ui`; the id of the item that was clicked. Not during a
/// full-screen preview, as on Windows.
pub(super) fn show(
    ui: &mut Ui,
    menu: &AppMenu,
    resources: &bae_app::Resources,
    title: &str,
    dirty: bool,
    quick: &mut Option<Invocation>,
) -> Option<MenuId> {
    let hidden = resources
        .get::<bae_ui_motion::SharedSession>()
        .is_some_and(|session| session.lock().fullscreen_preview());
    if hidden {
        return None;
    }
    let mut chosen = None;
    if touch::enabled() {
        let (rect, _) =
            ui.allocate_exact_size(vec2(ui.available_width(), touch::HIT), egui::Sense::hover());
        touch_bar(ui, rect, menu, title, dirty, quick, &mut chosen);
        return chosen;
    }
    egui::Panel::top("bae-port-menu-bar").show(ui, |ui| {
        // A narrow screen (a phone) scrolls the bar sideways.
        ScrollArea::horizontal().show(ui, |ui| {
            egui::MenuBar::new().ui(ui, |ui| {
                ui.menu_button(label("Interface", "界面"), touch::mode_picker);
                for item in menu.native().items() {
                    if let MenuItemKind::Submenu(sub) = &item {
                        ui.menu_button(plain(&sub.text()), |ui| {
                            entries(ui, &sub.items(), menu, &mut chosen);
                        });
                    }
                }
            });
        });
    });
    chosen
}

/// What is left of `ui` below the bar. (The workbench fills its `max_rect`.)
pub(super) fn below(ui: &mut Ui) -> Ui {
    let rest = ui.available_rect_before_wrap();
    ui.new_child(UiBuilder::new().max_rect(rest))
}

fn entries(ui: &mut Ui, items: &[MenuItemKind], menu: &AppMenu, chosen: &mut Option<MenuId>) {
    let room = (ui.ctx().content_rect().height() - 60.0).max(120.0);
    ScrollArea::vertical().max_height(room).show(ui, |ui| {
        for item in items {
            match item {
                MenuItemKind::Submenu(sub) => {
                    ui.add_enabled_ui(sub.is_enabled(), |ui| {
                        ui.menu_button(plain(&sub.text()), |ui| {
                            entries(ui, &sub.items(), menu, chosen);
                        });
                    });
                }
                MenuItemKind::MenuItem(item) => {
                    line(
                        ui,
                        item.id(),
                        &item.text(),
                        item.is_enabled(),
                        false,
                        menu,
                        chosen,
                    );
                }
                MenuItemKind::Check(item) => {
                    line(
                        ui,
                        item.id(),
                        &item.text(),
                        item.is_enabled(),
                        item.is_checked(),
                        menu,
                        chosen,
                    );
                }
                // Only separators are made on these platforms (`menu::predefined`).
                MenuItemKind::Predefined(_) => {
                    ui.separator();
                }
                MenuItemKind::Icon(_) => {}
            }
        }
    });
}

fn line(
    ui: &mut Ui,
    id: &MenuId,
    text: &str,
    enabled: bool,
    checked: bool,
    menu: &AppMenu,
    chosen: &mut Option<MenuId>,
) {
    let mut button = Button::new(plain(text)).selected(checked);
    if touch::enabled() {
        button = button.min_size(vec2(ui.available_width(), touch::HIT));
    } else if let Some(chord) = menu.contributed_chord(id.as_ref()) {
        button = button.shortcut_text(chord.display());
    }
    if ui.add_enabled(enabled, button).clicked() {
        *chosen = Some(id.clone());
        ui.close();
    }
}

/// A native title without its escapes (`&&` is one `&`).
fn plain(text: &str) -> String {
    text.replace("&&", "&")
}

/// The interface switcher is another page in the same narrow popup, not a
/// nested desktop menu that may have no space to open on either side.
#[derive(Clone, Debug, Default, Hash)]
struct TouchPath {
    groups: Vec<usize>,
    interface: bool,
}

fn touch_bar(
    ui: &mut Ui,
    rect: Rect,
    menu: &AppMenu,
    title: &str,
    dirty: bool,
    quick: &mut Option<Invocation>,
    chosen: &mut Option<MenuId>,
) {
    use touch::{BLUE, HIT, INK};
    let p = ui.painter();
    p.rect_filled(rect, 0.0, touch::BG);
    p.hline(rect.x_range(), rect.bottom(), Stroke::new(1.0, touch::LINE));
    // Keep the menu and the three history buttons usable on a 320 dp phone.
    // The project title is allowed to become a narrow, clipped cell before
    // those actions lose their touch targets.
    let menu_width = HIT.min(rect.width());
    let export_width = (if rect.width() < 360.0 { 68.0_f32 } else { 80.0 }).min(rect.width());
    let action_room = (rect.width() - menu_width - export_width).max(0.0);
    let action_width = (action_room / 3.0).min(HIT);
    let cell = |left: f32, width: f32| {
        Rect::from_min_size(pos2(left, rect.top()), vec2(width.max(0.0), rect.height()))
    };
    let menu_rect = cell(rect.left(), menu_width);
    let menu_key = touch::icon(ui, menu_rect, Icon::Menu, label("Menu", "菜单"), INK);
    let popup_width = (rect.width() - 16.0).clamp(180.0, 280.0);
    let room = (ui.ctx().content_rect().height() - touch::ime_height() - HIT - 26.0).max(HIT);
    let path_id = ui.id().with("android-menu-path");
    if menu_key.clicked() {
        ui.ctx()
            .data_mut(|d| d.insert_temp(path_id, TouchPath::default()));
    }
    egui::Popup::menu(&menu_key)
        .width(popup_width)
        .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
        .show(|ui| {
            let mut path = ui
                .ctx()
                .data(|d| d.get_temp::<TouchPath>(path_id))
                .unwrap_or_default();
            let mut items = menu.native().items();
            let mut name = String::new();
            for &idx in &path.groups {
                let Some(MenuItemKind::Submenu(sub)) = items.get(idx) else {
                    break;
                };
                name = plain(&sub.text());
                items = sub.items();
            }
            let item_width = (popup_width - 26.0).max(140.0);
            touch::control_style(ui);
            ui.set_width(item_width);
            ui.spacing_mut().item_spacing.y = 0.0;
            ScrollArea::vertical()
                .id_salt(&path)
                .max_height(room)
                .auto_shrink([false, true])
                .show(ui, |ui| {
                    let width = ui.available_width();
                    let interface = label("Interface", "界面");
                    if path.interface {
                        let back = touch::disclosure(ui, interface, width, Icon::ChevronLeft, true);
                        if back.clicked() {
                            path.interface = false;
                        }
                        touch::mode_picker(ui);
                        return;
                    }
                    if path.groups.is_empty() {
                        if ui
                            .add_sized([width, HIT], Button::new(label("Settings", "设置")))
                            .clicked()
                        {
                            *quick = Some(Invocation::new(bae_ui::settings::ACTION));
                            ui.close();
                        }
                        let next = touch::disclosure(ui, interface, width, Icon::ChevronRight, true);
                        path.interface = next.clicked();
                    } else {
                        let back = touch::disclosure(ui, &name, width, Icon::ChevronLeft, true);
                        if back.clicked() {
                            path.groups.pop();
                        }
                    }
                    for (idx, item) in items.iter().enumerate() {
                        match item {
                            MenuItemKind::Submenu(sub) => {
                                if touch::disclosure(
                                    ui,
                                    &plain(&sub.text()),
                                    width,
                                    Icon::ChevronRight,
                                    sub.is_enabled(),
                                )
                                .clicked()
                                {
                                    path.groups.push(idx);
                                }
                            }
                            MenuItemKind::MenuItem(it) => line(
                                ui,
                                it.id(),
                                &it.text(),
                                it.is_enabled(),
                                false,
                                menu,
                                chosen,
                            ),
                            MenuItemKind::Check(it) => line(
                                ui,
                                it.id(),
                                &it.text(),
                                it.is_enabled(),
                                it.is_checked(),
                                menu,
                                chosen,
                            ),
                            MenuItemKind::Predefined(_) => {
                                ui.separator();
                            }
                            MenuItemKind::Icon(_) => {}
                        }
                    }
                });
            ui.ctx().data_mut(|d| d.insert_temp(path_id, path));
        });
    let export = Rect::from_min_max(pos2(rect.right() - export_width, rect.top()), rect.max);
    let save = cell(export.left() - action_width, action_width);
    let redo = cell(save.left() - action_width, action_width);
    let undo = cell(redo.left() - action_width, action_width);
    let project = Rect::from_min_max(pos2(menu_rect.right(), rect.top()), undo.left_bottom());
    let project_key = touch::hit(ui, project, "project-menu", title);
    let title = if dirty {
        format!("{title} *")
    } else {
        title.to_owned()
    };
    let width = p
        .layout_no_wrap(title.clone(), FontId::proportional(touch::TITLE), INK)
        .size()
        .x;
    if project.width() > 2.0 {
        let end = (project.left() + width + 25.0).min(project.right() - 12.0);
        touch::text(
            ui,
            Rect::from_min_max(
                project.min,
                pos2(end.max(project.left() + 1.0) - 8.0, project.bottom()),
            ),
            &title,
            touch::TITLE,
            INK,
        );
        bae_ui::icons::paint(
            p,
            Rect::from_center_size(
                pos2(end.max(project.left() + 10.0), rect.center().y),
                Vec2::splat(16.0),
            ),
            Icon::ChevronDown,
            INK,
        );
    }
    egui::Popup::menu(&project_key).show(|ui| {
        touch::control_style(ui);
        ui.set_width(popup_width.min(210.0));
        ui.spacing_mut().item_spacing.y = 0.0;
        ScrollArea::vertical().max_height(room).show(ui, |ui| {
            for (name, action) in [
                (label("New project", "新建项目"), ids::NEW_PROJECT),
                (label("Open project", "打开项目"), ids::OPEN_PROJECT),
                (label("Save as…", "另存为…"), ids::SAVE_AS),
                (label("New composition", "新建合成"), "motion.new_comp"),
                (label("Import media", "导入素材"), "motion.file.import_file"),
                (
                    label("Fit canvas", "适配画布"),
                    "motion.viewer.fit_up_to_100",
                ),
                (label("Render queue", "渲染队列"), ids::OPEN_PANEL),
            ] {
                let button_width = ui.available_width();
                if ui
                    .add_sized([button_width, HIT], Button::new(name))
                    .clicked()
                {
                    *quick = Some(if action == ids::OPEN_PANEL {
                        Invocation::with_params(action, serde_json::json!({"id":"render_queue"}))
                    } else {
                        Invocation::new(action)
                    });
                    ui.close();
                }
            }
        });
    });
    for (r, sign, name, action) in [
        (undo, 1.0, label("Undo", "撤销"), ids::UNDO),
        (redo, -1.0, label("Redo", "重做"), ids::REDO),
    ] {
        if touch::hit(ui, r, action, name).clicked() {
            *quick = Some(Invocation::new(action));
        }
        let at = |x: f32, y: f32| r.center() + vec2(x * sign, y);
        let line = Stroke::new(2.3, INK);
        p.add(egui::Shape::line(
            vec![at(-4.0, -10.0), at(-11.0, -4.0), at(-4.0, 2.0)],
            line,
        ));
        p.add(egui::epaint::CubicBezierShape::from_points_stroke(
            [
                at(-10.0, -4.0),
                at(3.0, -5.0),
                at(12.0, -3.0),
                at(10.0, 9.0),
            ],
            false,
            egui::Color32::TRANSPARENT,
            line,
        ));
    }
    if touch::icon(ui, save, Icon::Save, label("Save", "保存"), INK).clicked() {
        *quick = Some(Invocation::new(ids::SAVE));
    }
    p.rect_filled(export.shrink2(vec2(4.0, 5.0)), 8.0, BLUE);
    let name = label("Export", "导出");
    p.text(
        export.center(),
        Align2::CENTER_CENTER,
        name,
        FontId::proportional(touch::SECTION),
        INK,
    );
    if touch::hit(ui, export, "export", name).clicked() {
        *quick = Some(Invocation::new("motion.add_to_render_queue"));
    }
}
