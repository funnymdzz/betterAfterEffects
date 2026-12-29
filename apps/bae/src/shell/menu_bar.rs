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
    if let Some(chord) = menu.contributed_chord(id.as_ref()) {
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
    let cell = |x| Rect::from_min_size(pos2(x, rect.top()), Vec2::splat(HIT));
    let menu_key = touch::icon(
        ui,
        cell(rect.left()),
        Icon::Menu,
        label("Menu", "菜单"),
        INK,
    );
    let room = (ui.ctx().content_rect().height() - HIT - 26.0).max(HIT);
    let path_id = ui.id().with("android-menu-path");
    if menu_key.clicked() {
        ui.ctx()
            .data_mut(|d| d.insert_temp(path_id, Vec::<usize>::new()));
    }
    egui::Popup::menu(&menu_key)
        .width(280.0)
        .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
        .show(|ui| {
            let mut path = ui
                .ctx()
                .data(|d| d.get_temp::<Vec<usize>>(path_id))
                .unwrap_or_default();
            let mut items = menu.native().items();
            let mut name = String::new();
            for &idx in &path {
                let Some(MenuItemKind::Submenu(sub)) = items.get(idx) else {
                    break;
                };
                name = plain(&sub.text());
                items = sub.items();
            }
            ui.spacing_mut().interact_size = vec2(254.0, HIT);
            ui.spacing_mut().item_spacing.y = 0.0;
            ScrollArea::vertical()
                .id_salt(&path)
                .max_height(room)
                .show(ui, |ui| {
                    if path.is_empty() {
                        ui.menu_button(label("Interface", "界面"), touch::mode_picker);
                    } else if ui.button(format!("‹   {name}")).clicked() {
                        path.pop();
                    }
                    for (idx, item) in items.iter().enumerate() {
                        match item {
                            MenuItemKind::Submenu(sub) => {
                                let title = format!("{}   ›", plain(&sub.text()));
                                if ui
                                    .add_enabled(
                                        sub.is_enabled(),
                                        Button::new(title).min_size(vec2(254.0, HIT)),
                                    )
                                    .clicked()
                                {
                                    path.push(idx);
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
    let export = Rect::from_min_max(pos2(rect.right() - 80.0, rect.top()), rect.max);
    let save = cell(export.left() - HIT);
    let redo = cell(save.left() - HIT);
    let undo = cell(redo.left() - HIT);
    let project = Rect::from_min_max(pos2(rect.left() + HIT, rect.top()), undo.left_bottom());
    let project_key = touch::hit(ui, project, "project-menu", title);
    let title = if dirty {
        format!("{title} *")
    } else {
        title.to_owned()
    };
    let width = p
        .layout_no_wrap(title.clone(), FontId::proportional(18.0), INK)
        .size()
        .x;
    let end = (project.left() + width + 25.0).min(project.right() - 12.0);
    touch::text(
        ui,
        Rect::from_min_max(project.min, pos2(end - 8.0, project.bottom())),
        &title,
        18.0,
        INK,
    );
    bae_ui::icons::paint(
        p,
        Rect::from_center_size(pos2(end, rect.center().y), Vec2::splat(16.0)),
        Icon::ChevronDown,
        INK,
    );
    egui::Popup::menu(&project_key).show(|ui| {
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
                if ui.add_sized([190.0, HIT], Button::new(name)).clicked() {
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
        FontId::proportional(17.0),
        INK,
    );
    if touch::hit(ui, export, "export", name).clicked() {
        *quick = Some(Invocation::new("motion.add_to_render_queue"));
    }
}
