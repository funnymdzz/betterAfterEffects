//! The phone uses the same preference schema, draft, host requests and live
//! previews as the desktop dialog. Rows and columns become a single flow.

use super::*;
use crate::a11y::Accessible;
use crate::dialog::mobile as sheet;
use crate::workbench::touch::{self, HIT, label};
use egui::{Button, Id, ScrollArea};

#[derive(Default)]
pub(super) struct Navigation {
    detail: bool,
    query: String,
    reveal: Option<&'static str>,
}

impl Navigation {
    pub(super) fn new(detail: bool) -> Self {
        Self {
            detail,
            ..Self::default()
        }
    }
}

impl SettingsDialog {
    pub(super) fn show_mobile(&mut self, ctx: &egui::Context) -> Outcome {
        let room = sheet::viewport(ctx);
        let size = vec2(room.width().min(640.0), room.height());
        let bounds = egui::Rect::from_center_size(room.center(), size);
        let mut cancel = false;
        let mut save = false;
        let mut back = false;
        let nested = self.confirm_reset || self.save_theme_name.is_some();
        let popup = egui::Popup::is_any_open(ctx);
        let editing = ctx
            .memory(|m| m.focused())
            .is_some_and(|id| egui::TextEdit::load_state(ctx, id).is_some());
        sheet::panel(ctx, Id::new("bae-settings-touch"), bounds, |ui, _| {
            if nested {
                ui.disable();
            }
            // Keep actions out of the scroll area even in landscape with the
            // keyboard up. Clone only after rendering: focus loss commits numbers.
            ui.horizontal(|ui| {
                if popup {
                    ui.disable();
                }
                let width = (ui.available_width() - 2.0 * ui.spacing().item_spacing.x) / 3.0;
                if self.mobile.detail {
                    back = sheet::action(ui, label("Back", "返回"), width, true, false).clicked();
                } else {
                    let title = RichText::new(label("Settings", "设置"))
                        .size(touch::TITLE)
                        .strong();
                    ui.add_sized([width, HIT], egui::Label::new(title));
                }
                cancel = sheet::action(ui, tr("Cancel"), width, true, false).clicked();
                save = sheet::action(ui, tr("OK"), width, true, true).clicked();
            });
            let detail = self.mobile.detail;
            let page = detail.then(|| self.page());
            ScrollArea::vertical()
                .id_salt(("preferences", page))
                .min_scrolled_height(1.0)
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    ui.spacing_mut().item_spacing.y = 8.0;
                    if detail {
                        ui.heading(tr(PAGES[self.page].title));
                        self.mobile_items(ui, PAGES[self.page].items);
                    } else {
                        self.mobile_index(ui);
                    }
                    ui.add_space(12.0);
                    sheet::reveal_input(ui);
                });
        });
        if !nested
            && !editing
            && !popup
            && ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, Key::Escape))
        {
            if self.mobile.detail {
                back = true;
            } else if !self.mobile.query.is_empty() {
                self.mobile.query.clear();
            } else {
                cancel = true;
            }
        }
        if back {
            self.mobile.detail = false;
            self.mobile.reveal = None;
        }
        if cancel {
            Outcome::Cancel
        } else if save {
            Outcome::Ok(self.draft.clone())
        } else {
            Outcome::None
        }
    }

    fn mobile_index(&mut self, ui: &mut Ui) {
        let prompt = label("Search settings", "搜索设置");
        ui.horizontal(|ui| {
            let width = (ui.available_width() - HIT - ui.spacing().item_spacing.x).max(1.0);
            let edit = dialog::text_edit(&mut self.mobile.query, width).hint_text(prompt);
            let input = ui
                .add_sized([width, HIT], edit)
                .labeled(egui::WidgetType::TextEdit, prompt);
            let clear = label("Clear search", "清空搜索");
            if sheet::close_button(ui, clear, !self.mobile.query.is_empty()).clicked() {
                self.mobile.query.clear();
                input.surrender_focus();
            }
        });
        let query = self.mobile.query.trim().to_lowercase();
        let matches = |s: &str| {
            s.to_lowercase().contains(&query)
                || tr(s).to_lowercase().contains(&query)
                || bae_prefs::i18n::zh(s).is_some_and(|zh| zh.to_lowercase().contains(&query))
        };
        if query.is_empty() {
            touch::device_options(ui);
            ui.separator();
        }
        let mut any = false;
        for (i, page) in PAGES.iter().enumerate() {
            let mut hits = Vec::new();
            if !query.is_empty() {
                schema::visit_here(page.items, &mut |pref| {
                    let option = matches!(pref.kind, Kind::Choice { options, .. }
                        if options.iter().any(|o| matches(o.label)));
                    if matches(pref.label)
                        || matches(pref.hint)
                        || pref.key.contains(&query)
                        || option
                    {
                        hits.push(pref);
                    }
                });
            }
            if !matches(page.title) && hits.is_empty() {
                continue;
            }
            any = true;
            if !hits.is_empty() {
                touch::section(ui, tr(page.title));
            }
            let entries = hits.len().max(1);
            for n in 0..entries {
                let pref = hits.get(n).copied();
                let name = pref.map_or_else(|| tr(page.title), a11y_name);
                if sheet::action(ui, name, ui.available_width(), true, false).clicked() {
                    self.page = i;
                    self.mobile.detail = true;
                    self.mobile.reveal = pref.map(|p| p.key);
                    ui.memory_mut(|m| m.stop_text_input());
                }
            }
        }
        if !any {
            ui.label(label("No matching settings", "没有匹配的设置"));
        }
    }

    fn mobile_items(&mut self, ui: &mut Ui, items: &'static [Item]) {
        for item in items {
            match item {
                Item::Row(list) => self.mobile_items(ui, list),
                Item::Cols(cols) => {
                    for col in *cols {
                        self.mobile_items(ui, col);
                    }
                }
                Item::Only(os, child) => {
                    if os.current() {
                        self.mobile_items(ui, std::slice::from_ref(*child));
                    }
                }
                Item::When(condition, child) => {
                    ui.add_enabled_ui(self.draft.holds(condition), |ui| {
                        self.mobile_items(ui, std::slice::from_ref(*child));
                    });
                }
                Item::Group(title, list) => {
                    ui.separator();
                    touch::section(ui, tr(title));
                    ui.add_enabled_ui(!Item::unsupported(list), |ui| self.mobile_items(ui, list));
                }
                Item::Fold(title, list) => {
                    let mut open = self.open_folds.contains(title);
                    if let Some(key) = self.mobile.reveal {
                        schema::visit_here(list, &mut |pref| open |= pref.key == key);
                    }
                    let glyph = if open {
                        crate::Icon::ChevronDown
                    } else {
                        crate::Icon::ChevronRight
                    };
                    let width = ui.available_width();
                    if touch::disclosure(ui, tr(title), width, glyph, true).clicked() {
                        open = !open;
                    }
                    if open {
                        if !self.open_folds.contains(title) {
                            self.open_folds.push(*title);
                        }
                        self.mobile_items(ui, list);
                    } else {
                        self.open_folds.retain(|t| t != title);
                    }
                }
                Item::P(pref) => {
                    let row = ui.push_id(pref.key, |ui| self.mobile_pref(ui, pref));
                    if self.mobile.reveal == Some(pref.key) {
                        row.response.scroll_to_me(Some(egui::Align::Min));
                        self.mobile.reveal = None;
                    }
                }
                Item::Table(name, columns) => {
                    ui.label(tr(name));
                    if let Some((_, rows)) = self.tables.iter().find(|(key, _)| key == name) {
                        for (i, row) in rows.iter().enumerate() {
                            let text = row
                                .cells
                                .iter()
                                .enumerate()
                                .map(|(n, cell)| match columns.get(n) {
                                    Some(column) => format!("{}: {cell}", tr(column)),
                                    None => cell.clone(),
                                })
                                .collect::<Vec<_>>()
                                .join("\n");
                            let choice = Button::new(text)
                                .min_size(vec2(ui.available_width(), HIT))
                                .selected(self.chosen == Some((*name, i)));
                            if ui.add(choice).clicked() {
                                self.chosen = Some((*name, i));
                            }
                        }
                    }
                }
                Item::Preview("graphics_memory") => {
                    ui.label(tr("GPU Memory:"));
                    self.memory_bar.show(ui, 0.0);
                }
                Item::Notes(title) => {
                    if let Some((_, notes)) = self.notes.iter().find(|(key, _)| key == title)
                        && !notes.is_empty()
                    {
                        ui.label(tr(title));
                        for note in notes {
                            ui.label(RichText::new(&note.name).strong());
                            ui.label(RichText::new(&note.path).color(touch::DIM));
                            ui.label(&note.text);
                        }
                    }
                }
                Item::Preview("about") => {
                    // Third-party host pages may still request a fixed width.
                    ScrollArea::horizontal().show(ui, |ui| self.item(ui, item));
                }
                _ => self.item(ui, item),
            }
        }
    }

    fn mobile_pref(&mut self, ui: &mut Ui, p: &'static Pref) {
        if p.key == bae_prefs::keys::SKIN {
            self.skin_control(ui);
            return;
        }
        let adobe = p.key != bae_prefs::keys::COLOR_THEME
            || self.draft.str(bae_prefs::keys::SKIN) == crate::skin::ADOBE;
        ui.add_enabled_ui(!p.unsupported && self.draft.enabled(p) && adobe, |ui| {
            let name = tr(p.label);
            match p.kind {
                Kind::Bool => {
                    let mut on = if p.unsupported {
                        matches!(p.default, bae_prefs::DefaultValue::Bool(true))
                    } else {
                        self.draft.bool(p.key)
                    };
                    let checkbox = egui::Checkbox::new(&mut on, name);
                    if ui
                        .add_sized([ui.available_width(), HIT], checkbox)
                        .changed()
                    {
                        self.set(p.key, on);
                    }
                }
                Kind::Slider {
                    min,
                    max,
                    left,
                    right,
                } => {
                    field_label(ui, name);
                    ui.label(format!("{}  —  {}", tr(left), tr(right)));
                    ui.spacing_mut().slider_width = ui.available_width();
                    let mut v = self.draft.float(p.key);
                    if ui
                        .add(egui::Slider::new(&mut v, min..=max).show_value(false))
                        .changed()
                    {
                        self.set(p.key, v.round());
                    }
                }
                Kind::Choice {
                    options,
                    style: Style::Theme | Style::Radio,
                } => {
                    field_label(ui, name);
                    for option in options {
                        let on = self.draft.str(p.key) == option.value;
                        let choice = Button::new(tr(option.label))
                            .selected(on)
                            .min_size(vec2(ui.available_width(), HIT));
                        if ui.add(choice).clicked() {
                            self.set(p.key, option.value);
                        }
                    }
                }
                Kind::Int { .. } | Kind::Float { .. } => {
                    field_label(ui, name);
                    // The shared control owns device-dependent bounds and units.
                    let quiet = Pref { quiet: true, ..*p };
                    ui.horizontal_wrapped(|ui| self.control(ui, &quiet));
                }
                _ => {
                    if p.quiet || matches!(p.kind, Kind::Path) {
                        field_label(ui, name);
                    }
                    self.control(ui, p);
                }
            }
        });
        if !p.hint.is_empty() {
            touch::note(ui, tr(p.hint));
        }
    }
}
