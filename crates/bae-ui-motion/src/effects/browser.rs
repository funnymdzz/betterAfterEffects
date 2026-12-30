//! The Effects & Presets panel: a search field and AE's effect categories as
//! a tree (sorted by their localized names like AE). A click selects an effect
//! or preset, the arrow keys move the selection (Left / Right close and open
//! its category). Double-click an effect to apply it to the selected layers,
//! or drag it onto a layer in the timeline or the composition viewer.
//! Effects BAE does not implement are greyed.

use crate::presets::{IndexedPreset, PresetIndex, PresetSource};
use bae_model::ColdSort as _;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashSet};
use std::sync::Arc;

use bae_ui::theme::color;
use bae_ui::widgets;
use bae_ui::{Invocation, Panel, PanelContext, TabInfo, tr};
use egui::{Sense, Ui, vec2};

use super::EffectDrag;
use crate::actions;
use crate::common;

/// The Effects & Presets panel.
#[derive(Default)]
pub struct EffectsPanel {
    search: String,
    /// Expanded categories when browsing without a search.
    open: HashSet<String>,
    /// Matches start expanded. A disclosure click applies to this query only.
    last_query: String,
    search_closed: HashSet<String>,
    options: Options,
    selection: Option<Selection>,
    /// Selectable rows as last drawn, in order, with the category each is in.
    rows: Vec<(Selection, Option<String>)>,
    /// Arrow keys since the last draw: rows to move by, and close (-) or
    /// open (+) the selection's category.
    step: i32,
    fold: i32,
    /// Scroll the selection into view.
    reveal: bool,
}

/// A row of the list.
type Rows = Vec<(Selection, Option<String>)>;

#[derive(Clone, PartialEq, Eq)]
enum Selection {
    Effect(String),
    Preset(Arc<std::path::Path>),
    Builtin(&'static str),
}

impl Selection {
    fn location<'a>(
        &'a self,
        installed: Option<&'a super::manager::Installed>,
    ) -> Option<&'a std::path::Path> {
        match self {
            Self::Builtin(_) => None,
            Self::Preset(path) => Some(path),
            Self::Effect(name) => installed?.location(name),
        }
    }
}

#[derive(Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
enum Grouping {
    #[default]
    Categories,
    Folders,
    Alphabetical,
}

#[derive(Serialize, Deserialize)]
#[serde(default)]
struct Options {
    show_effects: bool,
    show_presets: bool,
    all_depths: bool,
    gpu_only: bool,
    grouping: Grouping,
}

impl Default for Options {
    fn default() -> Self {
        Self {
            show_effects: true,
            show_presets: true,
            all_depths: true,
            gpu_only: false,
            grouping: Grouping::Categories,
        }
    }
}

const FOLDERS: &str = if cfg!(windows) {
    "Explorer Folders"
} else {
    "Finder Folders"
};
const REVEAL: &str = if cfg!(windows) {
    "Reveal in Explorer"
} else {
    "Reveal in Finder"
};

/// The Animation menu omits the ellipsis in Chinese. The panel menu includes it in both languages.
pub(super) fn save_preset_title() -> String {
    format!("{}...", tr("Save Animation Preset"))
}

impl Options {
    fn accepts(&self, capabilities: u8, depth: u8) -> bool {
        self.show_effects
            && (!self.gpu_only || capabilities & 8 != 0)
            && (depth == 1 || self.all_depths || capabilities & depth != 0)
    }
}

/// The project's color depth as an effect capability bit.
fn project_depth(stage: &bae_model::Stage) -> u8 {
    match bae_motion::project_settings::bit_depth(stage) {
        8 => 1,
        32 => 4,
        _ => 2,
    }
}

impl EffectsPanel {
    fn search_field(&mut self, ui: &mut Ui, id: egui::Id, scanning: bool) {
        ui.horizontal(|ui| {
            let label = scanning.then(|| {
                ui.painter().layout_no_wrap(
                    tr("Scanning…").to_owned(),
                    egui::TextStyle::Small.resolve(ui.style()),
                    color::ACCENT_HOVER,
                )
            });
            let width = ui.available_width();
            let gap = ui.spacing().item_spacing.x;
            // Keep enough room to type even in a narrow dock.
            let compact = label
                .as_ref()
                .is_some_and(|text| width < 90.0 + gap + text.size().x);
            let reserved = label
                .as_ref()
                .map_or(0.0, |text| gap + if compact { 10.0 } else { text.size().x });
            ui.add(
                egui::TextEdit::singleline(&mut self.search)
                    .id(id)
                    .hint_text(tr("Search"))
                    .desired_width((width - reserved).max(0.0)),
            );
            if let Some(text) = label {
                let status = if compact {
                    let (rect, response) = ui.allocate_exact_size(vec2(10.0, 10.0), Sense::hover());
                    ui.painter()
                        .circle_filled(rect.center(), 3.0, color::ACCENT_HOVER);
                    response
                } else {
                    ui.label(text)
                };
                status.on_hover_text(tr("Scanning plug-ins. More effects may appear."));
            }
        });
    }

    fn begin_query(&mut self, query: &str) {
        if query != self.last_query {
            self.search_closed.clear();
            query.clone_into(&mut self.last_query);
        }
    }

    fn expanded(&self, key: &str) -> bool {
        if self.last_query.is_empty() {
            self.open.contains(key)
        } else {
            !self.search_closed.contains(key)
        }
    }

    fn set_expanded(&mut self, key: &str, open: bool) {
        let (folders, add) = if self.last_query.is_empty() {
            (&mut self.open, open)
        } else {
            (&mut self.search_closed, !open)
        };
        if add {
            folders.insert(key.to_owned());
        } else {
            folders.remove(key);
        }
    }

    /// A folder's row, `label` as shown; whether what is in it is drawn.
    fn preset_folder(&mut self, ui: &mut Ui, key: &str, label: &str) -> bool {
        let mut open = self.expanded(key);
        ui.horizontal(|ui| {
            let toggle = widgets::disclosure(ui, &mut open).clicked();
            let label = ui.selectable_label(false, label).clicked();
            if label {
                open = !open;
            }
            if toggle || label {
                self.set_expanded(key, open);
            }
        });
        open
    }

    #[allow(clippy::too_many_arguments)]
    fn builtin_folders(
        &mut self,
        ui: &mut Ui,
        recipes: &'static [crate::presets::builtins::Recipe],
        prefix: &str,
        query: &str,
        apply: &mut Option<(PresetSource, crate::presets::Parts)>,
        rows: &mut Rows,
    ) {
        let segment = |r: &crate::presets::builtins::Recipe| {
            r.folder[prefix.len()..].split('/').next().unwrap_or("")
        };
        for group in recipes.chunk_by(|a, b| segment(a) == segment(b)) {
            let folder = segment(&group[0]);
            let path = format!("{prefix}{folder}");
            if !group.iter().any(|r| recipe_matches(r, query)) {
                continue;
            }
            if self.preset_folder(ui, &format!("presets/{path}"), tr(folder)) {
                ui.indent(&path, |ui| {
                    if group[0].folder != path {
                        self.builtin_folders(ui, group, &format!("{path}/"), query, apply, rows);
                    } else {
                        for r in group.iter().filter(|r| recipe_matches(r, query)) {
                            let selected = matches!(self.selection, Some(Selection::Builtin(n)) if n == r.name);
                            let resp = ui
                                .selectable_label(selected, tr(r.name))
                                .interact(egui::Sense::drag());
                            self.reveal_if(selected, &resp);
                            rows.push((Selection::Builtin(r.name), None));
                            if resp.clicked() { self.selection = Some(Selection::Builtin(r.name)); }
                            crate::drag_feedback::source(
                                &resp,
                                || crate::drag_feedback::Ghost::of(&resp, 1),
                                || EffectDrag::Preset(PresetSource::Builtin(r.name.into()), vec![r.build()].into()),
                            );
                            if bae_ui::clicks::double_clicked(&resp) { *apply = Some((PresetSource::Builtin(r.name.into()), vec![r.build()].into())); }
                        }
                    }
                });
            }
        }
    }

    /// The preset files in folder `below` ("" at the top) of `entries`, which
    /// are in folder order, its folders first. `key` names the list among the
    /// panel's open folders.
    #[allow(clippy::too_many_arguments)]
    fn preset_files(
        &mut self,
        ui: &mut Ui,
        key: &str,
        entries: &[IndexedPreset],
        below: &str,
        query: &str,
        apply: &mut Option<(PresetSource, crate::presets::Parts)>,
        rows: &mut Rows,
    ) {
        let here = entries.iter().take_while(|e| e.folder == below).count();
        let (files, deeper) = entries.split_at(here);
        let start = if below.is_empty() { 0 } else { below.len() + 1 };
        let folder = |e: &IndexedPreset| -> String {
            let rest = e.folder.get(start..).unwrap_or_default();
            rest.split('/').next().unwrap_or_default().to_owned()
        };
        for group in deeper.chunk_by(|a, b| folder(a) == folder(b)) {
            if !group.iter().any(|e| preset_matches(e, query)) {
                continue;
            }
            let name = folder(&group[0]);
            let path = format!("{}{name}", &group[0].folder[..start]);
            let id = format!("{key}/{path}");
            if self.preset_folder(ui, &id, &name) {
                ui.indent(&id, |ui| {
                    self.preset_files(ui, key, group, &path, query, apply, rows);
                });
            }
        }
        let files: Vec<_> = files.iter().filter(|e| preset_matches(e, query)).collect();
        // Rows out of sight only take their room: there can be thousands.
        let (height, gap) = (ui.spacing().interact_size.y, ui.spacing().item_spacing.y);
        let (top, seen) = (ui.cursor().top(), ui.clip_rect());
        let at = |y: f32| (((y - top) / (height + gap)).max(0.0) as usize).min(files.len());
        let shown = match self.reveal {
            true => 0..files.len(),
            false => at(seen.top())..(at(seen.bottom()) + 1).min(files.len()),
        };
        let room = |ui: &mut Ui, rows: usize| {
            if rows > 0 {
                ui.allocate_space(vec2(1.0, (height + gap) * rows as f32 - gap));
                // (The rows in sight are the same ones wherever the list is.)
                ui.skip_ahead_auto_ids(rows - 1);
            }
        };
        for (i, entry) in files.iter().enumerate() {
            if i == 0 {
                room(ui, shown.start);
            }
            if i == shown.end {
                room(ui, files.len() - shown.end);
            }
            if !shown.contains(&i) {
                rows.push((Selection::Preset(entry.path.clone()), None));
                continue;
            }
            let selected =
                matches!(&self.selection, Some(Selection::Preset(p)) if *p == entry.path);
            let resp = ui
                .selectable_label(selected, &entry.name)
                .interact(egui::Sense::drag());
            self.reveal_if(selected, &resp);
            rows.push((Selection::Preset(entry.path.clone()), None));
            crate::drag_feedback::source(
                &resp,
                || crate::drag_feedback::Ghost::of(&resp, 1),
                || EffectDrag::Preset(entry.source(), entry.parts()),
            );
            if resp.clicked() {
                self.selection = Some(Selection::Preset(entry.path.clone()));
            }
            if bae_ui::clicks::double_clicked(&resp) {
                *apply = Some((entry.source(), entry.parts()));
            }
        }
    }

    /// The arrow keys pressed since the last draw.
    fn navigate(&mut self) {
        let at = self
            .selection
            .as_ref()
            .and_then(|s| self.rows.iter().position(|(r, _)| r == s));
        if self.step != 0 && !self.rows.is_empty() {
            let last = self.rows.len() as i32 - 1;
            let next = match at {
                Some(i) => (i as i32 + self.step).clamp(0, last),
                None if self.step > 0 => 0,
                None => last,
            };
            self.selection = Some(self.rows[next as usize].0.clone());
            self.reveal = true;
        }
        if self.fold != 0
            && let Some(category) = at.and_then(|i| self.rows[i].1.clone())
        {
            self.set_expanded(&category, self.fold > 0);
        }
        (self.step, self.fold) = (0, 0);
    }

    fn reveal_if(&mut self, selected: bool, row: &egui::Response) {
        if selected && self.reveal {
            row.scroll_to_me(None);
            self.reveal = false;
        }
    }

    pub(super) fn restore(state: Option<&serde_json::Value>) -> Self {
        Self {
            options: state
                .and_then(|v| serde_json::from_value(v.clone()).ok())
                .unwrap_or_default(),
            ..Self::default()
        }
    }
}

/// Whether a search finds `preset`: by its name or a folder it is in.
fn preset_matches(preset: &IndexedPreset, query: &str) -> bool {
    query.is_empty() || preset.find.contains(query)
}

/// The same of one that BAE has built in, in both languages.
fn recipe_matches(recipe: &crate::presets::builtins::Recipe, query: &str) -> bool {
    let matches =
        |name: &str| name.to_lowercase().contains(query) || tr(name).to_lowercase().contains(query);
    matches(recipe.name) || recipe.folder.split('/').any(matches)
}

/// Category key of the user presets (AE lists it first).
const PRESETS: &str = "* Animation Presets";

/// The rows of the registered effects the AE directory does not list:
/// plugins' (with or without a category) and BAE's own. Pseudo effects come
/// with the projects that use them (AE lists only its own and the user's
/// PresetEffects.xml), and AE's preset controls only with presets: no list
/// shows either, nor plug-in effects whose makers took them out of use.
fn registry_rows(defs: &bae_app::Registry<bae_model::EffectDef>) -> Vec<Row> {
    let catalogued: HashSet<_> = super::directory().iter().map(|e| e.match_name).collect();
    defs.snapshot()
        .iter()
        .map(|entry| entry.item())
        .filter(|def| {
            !catalogued.contains(def.match_name.as_str())
                && def.category != bae_model::effect::UNLISTED
                && !bae_model::effect::is_pseudo(&def.match_name)
                && !bae_effects::is_preset_control(&def.match_name)
        })
        .map(|def| Row {
            match_name: def.match_name.clone(),
            name: tr(&def.name).to_owned(),
            category: super::listed_category(&def.category).to_owned(),
            folder: def
                .plugin
                .as_ref()
                .map_or_else(|| "Built-in Effects".into(), |p| p.id.clone()),
            capabilities: 7 | if def.gpu { 8 } else { 0 },
            extra: def.name.clone(),
        })
        .collect()
}

/// One effect row: an AE effect or a registered effect AE does not have.
struct Row {
    match_name: String,
    /// Shown name.
    name: String,
    /// Category (English key).
    category: String,
    folder: String,
    capabilities: u8,
    /// The other language's name (search matches both).
    extra: String,
}

impl Row {
    fn matches(&self, query: &str) -> bool {
        query.is_empty()
            || self.name.to_lowercase().contains(query)
            || self.extra.to_lowercase().contains(query)
            || self.match_name.to_lowercase().contains(query)
    }
}

#[cfg(target_os = "android")]
impl EffectsPanel {
    fn touch_search(&mut self, ui: &mut Ui, cx: &mut PanelContext<'_>) {
        use bae_ui::workbench::touch::{self as phone, HIT, INK, label};
        let (bar, _) = ui.allocate_exact_size(vec2(ui.available_width(), HIT), Sense::hover());
        let controls = egui::Rect::from_min_max(bar.right_top() - vec2(108.0, 0.0), bar.max);
        let search = egui::Rect::from_min_max(bar.min, controls.left_bottom());
        ui.put(
            search.shrink(5.0),
            egui::TextEdit::singleline(&mut self.search)
                .hint_text(label("Search effects", "搜索效果"))
                .font(egui::FontId::proportional(16.0)),
        );
        let title = label("Controls", "效果控件");
        phone::text(ui, controls, title, 16.0, INK);
        if phone::hit(ui, controls, "controls", title).clicked() {
            if let Some(layer) = super::selected_layers(cx).first() {
                super::open_controls(cx, layer);
            } else {
                cx.notice(label("Select a layer first.", "请先选择图层。"));
            }
        }
    }

    fn touch_rows(&mut self, ui: &mut Ui, cx: &mut PanelContext<'_>, mut rows: Vec<Row>) {
        use bae_ui::workbench::touch::{self as phone, BLUE, DIM, HIT, INK, label};
        use egui::{Rect, ScrollArea, pos2};
        let layers = super::selected_layers(cx);
        let mut body = phone::region(ui, "effects-list", ui.available_rect_before_wrap());
        if layers.is_empty() {
            body.add_space(6.0);
            body.colored_label(
                DIM,
                label(
                    "Select a layer to apply an effect.",
                    "选择图层后，点按 + 添加效果。",
                ),
            );
            body.add_space(6.0);
        }
        rows.sort_by(|a, b| (&a.category, &a.name).cmp(&(&b.category, &b.name)));
        if rows.is_empty() {
            body.label(label("No matching effects", "没有匹配的效果"));
        }
        let mut apply = None;
        ScrollArea::vertical()
            .id_salt(("matches", &self.search))
            .auto_shrink([false, false])
            .show_rows(&mut body, HIT, rows.len(), |ui, range| {
                for i in range {
                    let e = &rows[i];
                    let (r, _) =
                        ui.allocate_exact_size(vec2(ui.available_width(), HIT), Sense::hover());
                    let row = phone::region(ui, &e.match_name, r);
                    let add = Rect::from_min_size(r.right_top() - vec2(HIT, 0.0), vec2(HIT, HIT));
                    let name = Rect::from_min_max(r.min, add.left_bottom());
                    if matches!(&self.selection, Some(Selection::Effect(m)) if *m == e.match_name) {
                        row.painter().rect_filled(r, 0.0, phone::FIELD);
                    }
                    let (top, bottom) = (
                        pos2(name.right(), name.top() + 27.0),
                        pos2(name.left(), name.top() + 25.0),
                    );
                    phone::text(&row, Rect::from_min_max(name.min, top), &e.name, 16.0, INK);
                    phone::text(
                        &row,
                        Rect::from_min_max(bottom, name.max),
                        tr(&e.category),
                        12.0,
                        DIM,
                    );
                    if phone::hit(&row, name, "select", &e.name).clicked() {
                        self.selection = Some(Selection::Effect(e.match_name.clone()));
                    }
                    let can_apply = !layers.is_empty() && !bae_ui::read_only::locked(ui);
                    let ink = if can_apply { BLUE } else { DIM };
                    if phone::icon(
                        &row,
                        add,
                        bae_ui::Icon::Add,
                        label("Apply effect", "添加效果"),
                        ink,
                    )
                    .clicked()
                    {
                        if can_apply {
                            apply = Some(e.match_name.clone());
                        }
                    }
                    row.painter().hline(
                        r.x_range(),
                        r.bottom() - 0.5,
                        egui::Stroke::new(1.0, phone::LINE),
                    );
                }
            });
        if let Some(name) = apply {
            super::apply(cx, &layers, &name);
        }
    }
}

/// How far the lines about scripts keep from the edges of the panel.
const EDGE: f32 = 6.0;

/// The way to more effects and presets than there are here.
const MARKET: &str = "Find More in the Plug-in Market...";

/// The market, with what was looked for here.
fn open_market(cx: &mut PanelContext<'_>, search: &str) {
    let bae_ui::Invocation { id, mut params } = bae_ui::Invocation::plugin_market();
    if !search.trim().is_empty() {
        params["search"] = search.trim().into();
    }
    cx.invoke_with(&id, params);
}

/// A script or a project template of a plug-in. They are not in this list, and are looked for here
/// all the same: a line says where they are.
#[derive(Clone, Debug)]
pub struct PluggedTool {
    /// As it is shown.
    pub name: String,
    /// All it is found by.
    pub find: String,
    /// `Script: Animation > Script Tools`.
    pub place: String,
    /// What the button beside it is called, and does.
    pub button: String,
    pub does: Invocation,
}

/// Finds them in the plug-ins that are loaded (an app resource).
pub struct PluggedTools(pub Box<dyn Fn() -> Vec<PluggedTool> + Send + Sync>);

impl Panel for EffectsPanel {
    fn tab(&self, _cx: &PanelContext<'_>) -> TabInfo {
        TabInfo::new(tr("Effects & Presets"))
    }

    fn search(&mut self, text: &str) {
        self.search = text.to_owned();
        // (Whatever was hidden before, it is to be seen.)
        self.options = Options {
            grouping: self.options.grouping,
            ..Options::default()
        };
    }

    fn on_action(&mut self, action: &Invocation, cx: &mut PanelContext<'_>) -> bool {
        // The arrow keys move the selection here, not the selected layers (AE).
        if action.id == crate::tools::ids::NUDGE {
            let step = |k: &str| {
                action
                    .params
                    .get(k)
                    .and_then(|v| v.as_f64())
                    .map_or(0, |v| v.signum() as i32)
            };
            self.step += step("dy");
            self.fold += step("dx");
            return true;
        }
        let session = common::session(cx.resources);
        actions::handle(action, cx, &session)
    }

    fn save_state(&self) -> Option<serde_json::Value> {
        Some(serde_json::to_value(&self.options).unwrap())
    }

    fn menu(&mut self, ui: &mut Ui, cx: &mut PanelContext<'_>) {
        let session = common::session(cx.resources);
        let can_save = crate::presets::save::can_save(cx.stage, &session);
        if ui
            .add_enabled(can_save, egui::Button::new(save_preset_title()))
            .clicked()
        {
            ui.close();
            cx.invoke(actions::ids::SAVE_PRESET);
        }
        if ui.button(tr("Browse Presets...")).clicked() {
            ui.close();
            crate::presets::browse(cx, &session);
        }
        ui.separator();
        for (value, label) in [
            (Grouping::Categories, "Categories"),
            (Grouping::Folders, FOLDERS),
            (Grouping::Alphabetical, "Alphabetical"),
        ] {
            if ui
                .radio_value(&mut self.options.grouping, value, tr(label))
                .clicked()
            {
                ui.close();
            }
        }
        ui.separator();
        let at_eight_bpc = project_depth(cx.stage) == 1;
        let mut all_depths = at_eight_bpc || self.options.all_depths;
        if ui
            .add_enabled(
                !at_eight_bpc,
                egui::Checkbox::new(&mut all_depths, tr("Show Effects for All Color Depths")),
            )
            .changed()
        {
            self.options.all_depths = all_depths;
        }
        ui.checkbox(
            &mut self.options.gpu_only,
            tr("Show GPU Capable Effects Only"),
        );
        ui.checkbox(&mut self.options.show_effects, tr("Show Effects"));
        ui.checkbox(&mut self.options.show_presets, tr("Show Animation Presets"));
        ui.separator();
        let path = self
            .selection
            .as_ref()
            .and_then(|s| s.location(cx.resources.get::<super::manager::Installed>()));
        if ui
            .add_enabled(path.is_some(), egui::Button::new(tr(REVEAL)))
            .clicked()
            && let Some(path) = path
        {
            bae_platform::reveal(path);
            ui.close();
        }
        if ui.button(tr("Refresh List")).clicked() {
            if let Some(index) = cx.resources.get::<Arc<PresetIndex>>() {
                index.refresh(true);
            }
            ui.close();
        }
        ui.separator();
        if ui.button(tr("Manage Effects...")).clicked() {
            super::manager::open(cx);
            ui.close();
        }
        if ui.button(tr(MARKET)).clicked() {
            open_market(cx, &self.search);
            ui.close();
        }
    }

    fn ui(&mut self, ui: &mut Ui, cx: &mut PanelContext<'_>) {
        self.navigate();
        // Browse Presets…: the presets folder open, on top, unfiltered.
        let browse = std::mem::take(&mut common::session(cx.resources).lock().browse_presets);
        if browse {
            self.search.clear();
            self.options.show_presets = true;
            self.open.insert(PRESETS.to_owned());
        }
        #[cfg(target_os = "android")]
        let phone = bae_ui::workbench::touch::enabled() && !browse && !self.open.contains(PRESETS);
        #[cfg(not(target_os = "android"))]
        let phone = false;
        if phone {
            #[cfg(target_os = "android")]
            self.touch_search(ui, cx);
        } else {
            let scanning = cx
                .resources
                .get::<bae_aex::Again>()
                .is_some_and(bae_aex::Again::scanning);
            // (The same field whatever becomes of the panel around it: one that begins to scroll
            // gives what is in it other ids, and who types would lose the keyboard.)
            let id = egui::Id::new(("effects & presets search", cx.panel.as_str()));
            self.search_field(ui, id, scanning);
        }
        ui.add_space(4.0);
        let list_area = ui.available_rect_before_wrap();
        let registries = super::registries(cx.resources);
        let implemented = |m: &str| registries.as_ref().is_some_and(|r| r.def(m).is_some());
        // AE's effects, plus registered effects AE does not have (plugins)
        // under their own category; availability is read from the registry
        // every frame, so effects loaded or unloaded later show at once.
        let manager = cx.resources.get::<super::manager::Installed>();
        let mut rows: Vec<Row> = super::directory()
            .iter()
            .filter(|e| !manager.is_some_and(|m| m.disabled(e.match_name)))
            .map(|e| Row {
                match_name: e.match_name.to_owned(),
                name: tr(e.name).to_owned(),
                category: e.category.to_owned(),
                folder: "Built-in Effects".into(),
                capabilities: e.capabilities,
                extra: format!("{} {}", e.name, e.name_zh),
            })
            .collect();
        if let Some(r) = &registries {
            rows.extend(registry_rows(&r.defs));
        }
        let query = self.search.trim().to_lowercase();
        self.begin_query(&query);
        let depth = project_depth(cx.stage);
        rows.retain(|r| r.matches(&query) && self.options.accepts(r.capabilities, depth));
        #[cfg(target_os = "android")]
        if phone {
            rows.retain(|r| implemented(&r.match_name));
            self.touch_rows(ui, cx, rows);
            return;
        }
        let ((presets, users), ae) = cx
            .resources
            .get::<Arc<PresetIndex>>()
            .map(|index| {
                if self.options.show_presets {
                    index.refresh(false);
                }
                (index.listed(), index.ae())
            })
            .unwrap_or_default();
        if let Some(Selection::Preset(selected)) = &self.selection
            && !presets
                .iter()
                .chain(ae.iter().flat_map(|ae| ae.entries.iter()))
                .any(|entry| entry.path == *selected)
        {
            self.selection = None;
        }
        // Categories sorted by their shown names (AE sorts by localized name).
        let mut by_category: BTreeMap<String, (String, Vec<Row>)> = BTreeMap::new();
        for row in rows {
            let group = match self.options.grouping {
                Grouping::Categories => &row.category,
                Grouping::Folders => &row.folder,
                Grouping::Alphabetical => "",
            };
            by_category
                .entry(tr(group).to_owned())
                .or_insert_with(|| (group.to_owned(), Vec::new()))
                .1
                .push(row);
        }
        // (A search leaves no heading with nothing below it, as in AE.)
        let found = |entries: &[IndexedPreset]| entries.iter().any(|e| preset_matches(e, &query));
        let users_found = query.is_empty() || found(&presets[..users.min(presets.len())]);
        let presets_found = users_found
            || found(&presets)
            || ae.iter().any(|ae| found(&ae.entries))
            || (crate::presets::builtins::LIBRARY.iter()).any(|r| recipe_matches(r, &query));
        let mut apply: Option<String> = None;
        let mut apply_preset = None;
        let mut market = false;
        let tools = cx.resources.get::<PluggedTools>();
        let tools = tools.filter(|_| !query.is_empty()).map(|tools| (tools.0)());
        let mut tool = None;
        let mut list: Rows = Vec::new();
        let mut scroll = egui::ScrollArea::vertical().auto_shrink([false, false]);
        if browse {
            scroll = scroll.vertical_scroll_offset(0.0);
        }
        scroll
            .show(ui, |ui| {
                // * Animation Presets first, as in AE.
                if self.options.show_presets
                    && presets_found
                    && self.preset_folder(ui, PRESETS, tr(PRESETS))
                {
                    ui.indent(PRESETS, |ui| {
                        // The presets that come with the After Effects
                        // installed here, in its folders.
                        for ae in ae.iter() {
                            let key = format!("presets/ae/{}", ae.app);
                            if ae.entries.iter().any(|e| preset_matches(e, &query))
                                && self.preset_folder(ui, &key, &ae.app)
                            {
                                ui.indent(&key, |ui| {
                                    self.preset_files(ui, &key, &ae.entries, "", &query, &mut apply_preset, &mut list);
                                });
                            }
                        }
                        self.builtin_folders(ui, crate::presets::builtins::LIBRARY, "", &query, &mut apply_preset, &mut list);
                        // A folder for each plug-in, called as it is.
                        let (users, plugged) = presets.split_at(users.min(presets.len()));
                        self.preset_files(ui, "presets/plugged", plugged, "", &query, &mut apply_preset, &mut list);
                        if users_found && self.preset_folder(ui, "presets/user", tr("User Presets")) {
                            ui.indent("presets/user", |ui| {
                                self.preset_files(ui, "presets/user", users, "", &query, &mut apply_preset, &mut list);
                            });
                        }
                    });
                }
                for (shown, (category, mut effects)) in by_category {
                    if self.options.grouping != Grouping::Alphabetical {
                        let mut open = self.expanded(&category);
                        ui.horizontal(|ui| {
                            if widgets::disclosure(ui, &mut open).clicked() {
                                self.set_expanded(&category, open);
                            }
                            ui.label(&shown);
                        });
                        if !open {
                            continue;
                        }
                    }
                    effects.cold_sort_by(|a, b| a.name.cmp(&b.name));
                    for e in effects {
                        let can = implemented(&e.match_name);
                        ui.horizontal(|ui| {
                            if self.options.grouping != Grouping::Alphabetical {
                                ui.add_space(28.0);
                            }
                            let text = egui::RichText::new(&e.name).color(if can {
                                color::TEXT
                            } else {
                                color::TEXT_DISABLED
                            });
                            if !can {
                                ui.add(egui::Label::new(text).sense(Sense::hover()))
                                    .on_hover_text(tr("Not available in BAE yet"));
                                return;
                            }
                            let selected = matches!(&self.selection, Some(Selection::Effect(m)) if *m == e.match_name);
                            let resp = ui.add(
                                egui::Button::selectable(selected, text)
                                    .frame_when_inactive(false)
                                    .sense(Sense::click_and_drag()),
                            );
                            self.reveal_if(selected, &resp);
                            let folder = (self.options.grouping != Grouping::Alphabetical)
                                .then(|| category.clone());
                            list.push((Selection::Effect(e.match_name.clone()), folder));
                            if resp.clicked() {
                                self.selection = Some(Selection::Effect(e.match_name.clone()));
                            }
                            crate::drag_feedback::source(
                                &resp,
                                || crate::drag_feedback::Ghost::of(&resp, 1),
                                || EffectDrag::Effect(e.match_name.clone()),
                            );
                            if bae_ui::clicks::double_clicked(&resp) {
                                apply = Some(e.match_name.clone());
                            }
                        });
                    }
                }
                for found in tools.iter().flatten() {
                    if !found.find.to_lowercase().contains(&query) {
                        continue;
                    }
                    // Two lines, neither wider than the panel.
                    let line = vec2(ui.available_width(), ui.spacing().interact_size.y);
                    let from_right = egui::Layout::right_to_left(egui::Align::Center);
                    ui.allocate_ui_with_layout(line, from_right, |ui| {
                        ui.add_space(EDGE);
                        if widgets::link(ui, &found.button).clicked() {
                            tool = Some(found.does.clone());
                        }
                        let rest = egui::Layout::left_to_right(egui::Align::Center);
                        ui.with_layout(rest, |ui| {
                            ui.add_space(EDGE);
                            ui.add(egui::Label::new(&found.name).truncate());
                        });
                    });
                    ui.horizontal(|ui| {
                        ui.add_space(EDGE);
                        let place = egui::RichText::new(&found.place).weak();
                        ui.add(egui::Label::new(place).truncate());
                    });
                }
                // Not here: perhaps there.
                if !query.is_empty() {
                    ui.add_space(8.0);
                    market = widgets::link(ui, tr(MARKET)).clicked();
                }
            });
        self.rows = list;
        if market {
            open_market(cx, &self.search);
        }
        if let Some(Invocation { id, params }) = tool {
            cx.invoke_with(&id, params);
        }
        // Properties, items and effects dragged onto the list are saved in a
        // preset (AE: not on the search field).
        if ui.rect_contains_pointer(list_area)
            && let Some(parts) = crate::presets::save::dragged(ui.ctx())
        {
            crate::drag_feedback::accept(ui.ctx());
            if crate::drag_feedback::released(ui.ctx()) {
                egui::DragAndDrop::clear_payload(ui.ctx());
                let session = common::session(cx.resources);
                let what = crate::presets::save::dropped(cx.stage, &session, &parts);
                session.lock().preset_to_save = what;
                cx.invoke(actions::ids::SAVE_PRESET);
            }
        }
        // Double-click: onto the active composition's selected layers (one
        // undo step); without one, nothing happens (AE).
        if let Some(m) = apply {
            let layers = super::selected_layers(cx);
            super::apply(cx, &layers, &m);
        }
        if let Some((source, parts)) = apply_preset {
            let selected = super::selected_layers(cx);
            crate::presets::apply_to_selection(cx, &selected, &source, &parts);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Registered effects AE's directory does not have are listed, a
    /// plug-in's with no category too (under the plug-in's folder); AE's
    /// preset controls are not: they come with presets.
    #[test]
    fn uncategorized_plugin_effects_are_listed_but_not_preset_controls() {
        use bae_render::effect::registry_id;
        let mut app = bae_app::AppBuilder::new();
        app.add_module(bae_effects::EffectsModule);
        let defs = app.build().registry::<bae_model::EffectDef>();
        let owner = bae_app::Owner::plugin("vendor");
        for (m, plugin, category) in [
            ("Vendor Glow", true, ""),
            ("Vendor Edge", false, ""),
            ("Vendor Old", true, bae_model::effect::UNLISTED),
        ] {
            let def = bae_model::EffectDef {
                match_name: m.into(),
                name: m.into(),
                category: category.into(),
                plugin: plugin.then(|| bae_model::PluginRef {
                    id: "vendor".into(),
                    version: "1".into(),
                }),
                params: Vec::new(),
                thread_safe: true,
                gpu: false,
            };
            defs.register(owner.clone(), registry_id(m).into_owned(), def)
                .unwrap();
        }
        let rows = registry_rows(&defs);
        let listed = |m: &str| rows.iter().find(|r| r.match_name == m);
        assert_eq!(
            listed("Vendor Glow").map(|r| r.folder.as_str()),
            Some("vendor")
        );
        // The group they are in has a title.
        assert_eq!(
            listed("Vendor Glow").map(|r| r.category.as_str()),
            Some("Uncategorized")
        );
        assert!(listed("Vendor Edge").is_some());
        assert!(listed("Vendor Old").is_none());
        for m in [
            "ADBE CM Throw",
            "ADBE Sample Image",
            "ADBE Separate XYZ Position",
        ] {
            assert!(defs.contains(&registry_id(m)), "{m} is registered");
            assert!(listed(m).is_none(), "{m} is listed");
        }
    }

    /// Up / Down move through the rows as drawn (search results too), Left /
    /// Right close and open the selection's category.
    #[test]
    fn arrow_keys_move_the_selection() {
        let effect = |m: &str| {
            (
                Selection::Effect(m.into()),
                Some("Blur & Sharpen".to_owned()),
            )
        };
        let mut panel = EffectsPanel {
            rows: vec![
                (Selection::Builtin("Fade In"), None),
                effect("a"),
                effect("b"),
            ],
            ..Default::default()
        };
        panel.step = 1;
        panel.navigate();
        assert!(panel.selection == Some(Selection::Builtin("Fade In")) && panel.reveal);
        panel.step = 5;
        panel.navigate();
        assert!(panel.selection == Some(Selection::Effect("b".into())));
        panel.step = -1;
        panel.fold = 1;
        panel.navigate();
        assert!(panel.selection == Some(Selection::Effect("a".into())));
        assert!(panel.open.contains("Blur & Sharpen"));
        panel.fold = -1;
        panel.navigate();
        assert!(!panel.open.contains("Blur & Sharpen"));
    }
    #[test]
    fn scanning_hint_fits_the_dock_and_leaves_the_query_alone() {
        let ctx = egui::Context::default();
        let mut panel = EffectsPanel {
            search: "element".into(),
            ..Default::default()
        };
        for (width, scanning, visible) in [
            (240.0, false, false),
            (240.0, true, true),
            (80.0, true, false),
            (240.0, false, false),
        ] {
            let mut output = ctx.run_ui(egui::RawInput::default(), |ui| {
                ui.set_width(width);
                panel.search_field(ui, egui::Id::new("search"), scanning);
                assert!(ui.min_rect().width() <= width + 1.0);
            });
            output.textures_delta.clear();
            let has_label = output.shapes.iter().any(
                |s| matches!(&s.shape, egui::Shape::Text(t) if t.galley.text() == tr("Scanning…")),
            );
            assert_eq!(has_label, visible, "width {width}, scanning {scanning}");
            let has_dot = output.shapes.iter().any(
                |s| matches!(&s.shape, egui::Shape::Circle(c) if c.fill == color::ACCENT_HOVER),
            );
            assert_eq!(has_dot, scanning && !visible);
            assert_eq!(panel.search, "element");
        }
    }

    #[test]
    fn search_folds_last_for_the_query_and_leave_browsing_untouched() {
        let mut panel = EffectsPanel::default();
        panel.set_expanded(PRESETS, true);
        let folder = "presets/Shapes/Elements";
        panel.begin_query("element");
        assert!(panel.expanded(folder));
        panel.set_expanded(folder, false);
        panel.set_expanded(PRESETS, false);
        panel.begin_query("element");
        assert!(!panel.expanded(PRESETS));
        panel.set_expanded(PRESETS, true);
        assert!(!panel.expanded(folder));
        panel.begin_query("elements");
        assert!(panel.expanded(folder));
        panel.set_expanded(PRESETS, false);
        panel.begin_query("");
        assert!(panel.expanded(PRESETS));
        assert!(!panel.expanded(folder));
    }

    #[test]
    fn depth_and_gpu_filters_combine_and_persist() {
        let options = Options {
            gpu_only: true,
            all_depths: false,
            ..Default::default()
        };
        let flags = |name| {
            super::super::directory()
                .iter()
                .find(|e| e.match_name == name)
                .unwrap()
                .capabilities
        };
        assert!(options.accepts(flags("ADBE Gaussian Blur 2"), 4));
        assert!(!options.accepts(flags("ADBE Gaussian Blur"), 4));
        assert!(!options.accepts(8 | 1, 4));
        let state = serde_json::to_value(options).unwrap();
        let restored = EffectsPanel::restore(Some(&state));
        assert_eq!(restored.save_state(), Some(state));
    }
}
