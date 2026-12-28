//! Port: the menu bar drawn in the window, where the system has none (Linux, Android).
//!
//! `menu::AppMenu` keeps the whole menu bar as muda items on every platform: titles, check
//! marks, what is greyed. On Linux and Android muda draws nothing, so this draws those same
//! items with egui; a click goes the way of a native menu's (`UserEvent::Menu`). The keys
//! need nothing here: no native menu takes them, so they reach the UI's keymap.

use egui::{Button, ScrollArea, Ui, UiBuilder};
use muda::{MenuId, MenuItemKind};

use super::menu::AppMenu;

/// Draws the bar at the top of `ui`; the id of the item that was clicked. Not during a
/// full-screen preview, as on Windows.
pub(super) fn show(ui: &mut Ui, menu: &AppMenu, resources: &bae_app::Resources) -> Option<MenuId> {
    let hidden = resources
        .get::<bae_ui_motion::SharedSession>()
        .is_some_and(|session| session.lock().fullscreen_preview());
    if hidden {
        return None;
    }
    let mut chosen = None;
    egui::Panel::top("bae-port-menu-bar").show(ui, |ui| {
        #[cfg(target_os = "android")]
        if bae_ui::workbench::touch::enabled(ui.ctx()) {
            ui.spacing_mut().interact_size = egui::vec2(48.0, 44.0);
        }
        // A narrow screen (a phone) scrolls the bar sideways.
        ScrollArea::horizontal().show(ui, |ui| {
            egui::MenuBar::new().ui(ui, |ui| {
                #[cfg(target_os = "android")]
                bae_ui::workbench::touch::switch(ui);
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
    #[cfg(target_os = "android")]
    if bae_ui::workbench::touch::enabled(ui.ctx()) {
        ui.spacing_mut().interact_size.y = 44.0;
    }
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
