//! A row tap selects a source or enters a composition. Only the separate plus
//! button inserts a layer, using the same checks as a project-panel drop.

use super::*;
use bae_ui::workbench::touch::{self as phone, BLUE, DIM, HIT, INK, label};

impl ProjectPanel {
    pub(super) fn touch_media(
        &mut self,
        ui: &mut Ui,
        cx: &mut PanelContext<'_>,
        session: &SharedSession,
    ) {
        let (bar, _) = ui.allocate_exact_size(vec2(ui.available_width(), HIT), Sense::hover());
        let add = Rect::from_min_max(bar.right_top() - vec2(88.0, 0.0), bar.max);
        let search = Rect::from_min_max(bar.min, add.left_bottom());
        let field = ui.put(
            search.shrink(5.0),
            egui::TextEdit::singleline(&mut self.search)
                .hint_text(label("Search media", "搜索素材"))
                .font(egui::FontId::proportional(16.0)),
        );
        if std::mem::take(&mut self.focus_search) {
            field.request_focus();
        }
        ui.painter().rect_filled(add.shrink(5.0), 7.0, BLUE);
        let title = label("Import", "导入");
        ui.painter().text(
            add.center(),
            Align2::CENTER_CENTER,
            title,
            egui::FontId::proportional(16.0),
            INK,
        );
        if phone::hit(ui, add, "import", title).clicked() {
            cx.invoke(crate::actions::ids::IMPORT_FILE);
        }
        let effects = crate::effects::registries(cx.resources);
        let rows = self.rows(cx.stage, effects.as_ref());
        let (active, selected) = {
            let s = session.lock();
            (s.active_comp.clone(), s.selected_items.clone())
        };
        if rows.is_empty() {
            common::empty_hint(
                ui,
                label("No items", "暂无素材"),
                label(
                    "Import media or create a composition.",
                    "导入素材或新建合成。",
                ),
            );
            return;
        }
        let mut list = phone::region(ui, "media-list", ui.available_rect_before_wrap());
        let mut scroll = egui::ScrollArea::vertical().auto_shrink([false, false]);
        if let Some(item) = self.scroll_to.take()
            && let Some(i) = rows.iter().position(|r| r.path == item)
        {
            scroll = scroll.vertical_scroll_offset(i as f32 * HIT);
        }
        scroll.show_rows(&mut list, HIT, rows.len(), |ui, range| {
            for i in range {
                let row = &rows[i];
                let path = &row.path;
                let (r, _) =
                    ui.allocate_exact_size(vec2(ui.available_width(), HIT), Sense::hover());
                let mut child = phone::region(ui, path.as_str(), r);
                let ui = &mut child;
                if selected.contains(path) {
                    ui.painter().rect_filled(r, 0.0, phone::FIELD);
                }
                let glyph = match row.kind {
                    ItemKind::Folder if self.collapsed.contains(path) => Icon::ChevronRight,
                    ItemKind::Folder => Icon::ChevronDown,
                    ItemKind::Comp => Icon::Composition,
                    _ => Icon::Picture,
                };
                let mark = pos2(
                    r.left() + 20.0 + row.depth.min(4) as f32 * 12.0,
                    r.center().y,
                );
                let missing = matches!(
                    self.unavailable.get(path),
                    Some(crate::footage_status::Unavailable::Missing)
                );
                let icon = Rect::from_center_size(mark, vec2(20.0, 20.0));
                if missing {
                    crate::footage_status::paint_icon(ui.painter(), icon);
                } else {
                    icons::paint(
                        ui.painter(),
                        icon,
                        glyph,
                        if active.as_ref() == Some(path) {
                            BLUE
                        } else {
                            DIM
                        },
                    );
                }
                let add = Rect::from_min_size(r.right_top() - vec2(HIT, 0.0), vec2(HIT, HIT));
                let content = Rect::from_min_max(r.min, add.left_bottom());
                let field = Rect::from_min_max(pos2(mark.x + 11.0, r.top()), content.max);
                let name = query::display_name_of(cx.stage, path);
                if self.rename.as_ref().is_some_and(|(p, _)| p == path) {
                    let id = ui.id().with("rename");
                    if let Some((_, buf)) = &mut self.rename
                        && let Some(out) = common::rename_field(ui, field, buf, id)
                    {
                        if let Some(text) = out.filter(|n| !n.trim().is_empty() && n != &name) {
                            cx.invoke_with(
                                "attr.set",
                                json!({"path":path,"attr":"name","value":Value::String(text)}),
                            );
                        }
                        self.rename = None;
                    }
                } else {
                    phone::text(ui, field, &name, 15.0, INK);
                    if phone::hit(ui, content, "item", &name).clicked() {
                        session.lock().selected_items = vec![path.clone()];
                        match row.kind {
                            ItemKind::Folder => {
                                if !self.collapsed.remove(path) {
                                    self.collapsed.insert(path.clone());
                                }
                            }
                            ItemKind::Comp => {
                                session.lock().open_comp(path);
                                cx.open_panel("timeline");
                            }
                            _ if missing => {
                                crate::import::choose_replacement(cx, path.clone());
                            }
                            _ => {}
                        }
                    }
                }
                if row.kind != ItemKind::Folder && !missing {
                    let drag = ItemDrag(vec![path.clone()]);
                    let can_add = active
                        .as_ref()
                        .is_some_and(|comp| !drag.layer_items(cx.stage, comp).is_empty());
                    if can_add
                        && phone::icon(
                            ui,
                            add,
                            Icon::Add,
                            label("Add to composition", "添加至合成"),
                            BLUE,
                        )
                        .clicked()
                    {
                        drag.add_as_layer(cx, session, DropPlacement::Selected);
                        cx.open_panel("timeline");
                    } else if active.is_none()
                        && row.kind != ItemKind::Comp
                        && phone::icon(
                            ui,
                            add,
                            Icon::Add,
                            label("New composition from selection", "从所选素材新建合成"),
                            BLUE,
                        )
                        .clicked()
                    {
                        session.lock().selected_items = vec![path.clone()];
                        cx.invoke(crate::actions::ids::NEW_COMP_FROM_SELECTION);
                    }
                }
                ui.painter().hline(
                    r.x_range(),
                    r.bottom() - 0.5,
                    egui::Stroke::new(1.0, phone::LINE),
                );
            }
        });
    }
}
