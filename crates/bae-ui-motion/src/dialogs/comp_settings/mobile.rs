//! Composition Settings in the phone sheet. Only the sheet scrolls: every
//! control, including wrapped labels and the preview toggle, takes part in its
//! normal layout. No desktop row coordinates or nested scroll viewports.

use bae_ui::color_picker::{self, ColorEdit};
use bae_ui::dialog::{self, Outcome};
use bae_ui::widgets::{self, HotNumber};
use bae_ui::workbench::touch::{HIT, note, section};
use bae_ui::{Accessible as _, tr};
use egui::{Id, Ui, vec2};

use super::{
    CompSettings, FRAME_RATES, MAX_DURATION_S, MAX_START_S, MOTION_BLUR_HELP, Number, PIXEL_ASPECTS,
    RENDERER_HELP, RENDERERS, RESOLUTIONS, Values, anchor_grid, fields, fps_editor, fps_text,
    frame_aspect_text, frame_size_text, renderer_notes,
};

impl CompSettings {
    pub(super) fn mobile_body(&mut self, ui: &mut Ui, id: Id) -> Outcome {
        let editing_number = self.editing_number(ui, id);
        // Don't bring up the keyboard just for opening the sheet in landscape.
        field(ui, tr("Composition Name:"), |ui| {
            let width = ui.available_width();
            let _ = ui
                .add(dialog::text_edit(&mut self.name, width).id(id.with("name")))
                .labeled(egui::WidgetType::TextEdit, tr("Composition Name"));
        });

        // Finish the old tab's edits on the tap that moves focus away from
        // them. Scope the auto ids so hot-number buffers cannot cross tabs.
        let tab = self.tab;
        let names = [tr("Basic"), tr("Advanced"), tr("3D Renderer")];
        if dialog::tabs(ui, &mut self.tab, &names) {
            ui.ctx().request_repaint();
        }
        ui.separator();
        ui.push_id(tab, |ui| match tab {
            0 => self.mobile_basic(ui, id),
            1 => self.mobile_advanced(ui),
            _ => self.mobile_renderer(ui, id),
        });
        ui.separator();
        dialog::enabled_ui(ui, !self.is_new(), |ui| {
            widgets::checkbox(ui, &mut self.preview, tr("Preview"));
        });
        self.sub_dialogs(ui, id, editing_number);
        dialog::buttons(ui, self.valid())
    }

    fn mobile_basic(&mut self, ui: &mut Ui, id: Id) {
        ui.horizontal(|ui| {
            ui.label(tr("Preset:"));
            let user = self.presets.iter().position(|p| p.matches(&self.values));
            self.preset_actions(ui, user);
        });
        let old_size = (self.values.width, self.values.height);
        let width = ui.available_width();
        let _ = self.preset_picker(ui, id, width);
        let v = &mut self.values;
        if old_size != (v.width, v.height) {
            self.aspect = f64::from(v.width) / f64::from(v.height);
        }

        let unit = format!(" {}", tr("px"));
        ui.columns(2, |cols| {
            let mut w = f64::from(v.width);
            let size = Number(&mut w, 1.0..=30000.0, &unit, "Width");
            if numeric(&mut cols[0], "Width:", size) {
                v.width = w.round() as u32;
                if self.lock_aspect {
                    v.height = ((w / self.aspect).round() as u32).clamp(1, 30000);
                }
            }
            let mut h = f64::from(v.height);
            let size = Number(&mut h, 1.0..=30000.0, &unit, "Height");
            if numeric(&mut cols[1], "Height:", size) {
                v.height = h.round() as u32;
                if self.lock_aspect {
                    v.width = ((h * self.aspect).round() as u32).clamp(1, 30000);
                }
            }
        });
        let ratio = frame_aspect_text(v.width, v.height, 1.0);
        let lock = tr("Lock Aspect Ratio to {ratio}").replace("{ratio}", &ratio);
        if widgets::checkbox(ui, &mut self.lock_aspect, &lock).changed() {
            self.aspect = f64::from(v.width) / f64::from(v.height);
        }

        field(ui, tr("Pixel Aspect Ratio:"), |ui| {
            let selected = PIXEL_ASPECTS
                .iter()
                .position(|(_, a)| (a - v.pixel_aspect).abs() < 1e-3);
            let custom = format!("{} ({:.2})", tr("Custom"), v.pixel_aspect);
            let names = PIXEL_ASPECTS.iter().map(|(name, _)| tr(name));
            let label = tr("Pixel Aspect Ratio");
            if let Some(i) = choice(ui, id.with("par"), label, names, selected, &custom) {
                v.pixel_aspect = PIXEL_ASPECTS[i].1;
            }
        });
        let ratio = frame_aspect_text(v.width, v.height, v.pixel_aspect);
        note(ui, format!("{} {ratio}", tr("Frame Aspect Ratio:")));
        ui.separator();

        field(ui, tr("Frame Rate:"), |ui| {
            ui.horizontal_wrapped(|ui| {
                fps_editor(ui, v, &mut self.fps_text, 96.0);
                ui.label(tr("frames per second"));
            });
        });
        let rates: Vec<_> = FRAME_RATES.iter().map(|f| Some(fps_text(*f))).collect();
        let selected = FRAME_RATES.iter().position(|f| (*f - v.fps).abs() < 1e-3);
        let presets = tr("Frame Rate Presets");
        if let Some(i) = widgets::list_dropdown(
            ui,
            id.with("fps-menu"),
            presets,
            selected,
            &rates,
            width,
            presets,
        ) {
            v.set_fps(FRAME_RATES[i]);
            self.fps_text = None;
        }
        let supports_drop = widgets::supports_drop_frame(v.fps);
        dialog::enabled_ui(ui, supports_drop, |ui| {
            let names = [tr("Drop Frame"), tr("Non-Drop Frame")].into_iter();
            let selected = Some(usize::from(!(v.drop_frame && supports_drop)));
            if let Some(i) = choice(ui, id.with("df"), tr("Timecode"), names, selected, "") {
                v.drop_frame = i == 0;
            }
        });
        ui.separator();

        field(ui, tr("Resolution:"), |ui| {
            let selected = RESOLUTIONS
                .iter()
                .position(|(_, s)| *s != 0 && v.resolution == [*s, *s]);
            let names = RESOLUTIONS.iter().map(|(name, _)| tr(name));
            let label = tr("Resolution");
            if let Some(i) = choice(ui, id.with("res"), label, names, selected, tr("Custom")) {
                match RESOLUTIONS[i].1 {
                    0 => self.custom_resolution = Some(v.resolution.map(|s| f64::from(s.max(1)))),
                    step => v.resolution = [step, step],
                }
            }
        });
        let w = v.width.div_ceil(v.resolution[0].max(1));
        let h = v.height.div_ceil(v.resolution[1].max(1));
        note(
            ui,
            tr("{w} x {h}, {size} per 8bpc frame")
                .replace("{w}", &w.to_string())
                .replace("{h}", &h.to_string())
                .replace("{size}", &frame_size_text(w, h)),
        );
        timecodes(ui, v);
        ui.separator();
        field(ui, tr("Background Color:"), |ui| {
            ui.horizontal_wrapped(|ui| {
                let title = tr("Background Color");
                let size = vec2(80.0, HIT);
                if let ColorEdit::Commit(c) =
                    color_picker::color_button(ui, "comp-bg", &mut v.bg, size, title, title)
                {
                    v.bg = c;
                }
                if let Some(rgb) = color_picker::eyedropper_button(ui, id.with("bg-dropper")) {
                    v.bg = [rgb[0], rgb[1], rgb[2], 1.0];
                }
                if v.bg[..3].iter().all(|c| *c == 0.0) {
                    ui.label(tr("Black"));
                }
            });
        });
    }

    fn mobile_advanced(&mut self, ui: &mut Ui) {
        field(ui, tr("Anchor:"), |ui| {
            dialog::enabled_ui(ui, !self.is_new(), |ui| anchor_grid(ui, &mut self.anchor));
        });
        let v = &mut self.values;
        let frame_rate = tr("Preserve frame rate when nested or in render queue");
        let resolution = tr("Preserve resolution when nested");
        widgets::checkbox(ui, &mut v.preserve_frame_rate, frame_rate);
        widgets::checkbox(ui, &mut v.preserve_resolution, resolution);
        ui.separator();
        section(ui, tr("Motion Blur"));
        let (mut samples, mut limit) = (v.samples as f64, v.adaptive_limit as f64);
        ui.columns(2, |cols| {
            let angle = Number(&mut v.shutter_angle, 0.0..=720.0, " °", "Shutter Angle Value");
            let phase = Number(
                &mut v.shutter_phase,
                -360.0..=360.0,
                " °",
                "Shutter Phase Value",
            );
            numeric(&mut cols[0], "Shutter Angle:", angle);
            numeric(&mut cols[1], "Shutter Phase:", phase);
        });
        ui.columns(2, |cols| {
            let samples = Number(&mut samples, 2.0..=64.0, "", "Samples Per Frame");
            let limit = Number(&mut limit, 64.0..=256.0, "", "Adaptive Sample Limit");
            numeric(&mut cols[0], "Samples Per Frame:", samples);
            numeric(&mut cols[1], "Adaptive Sample Limit:", limit);
        });
        v.samples = samples as i64;
        v.adaptive_limit = limit as i64;
        note(ui, tr(MOTION_BLUR_HELP));
    }

    fn mobile_renderer(&mut self, ui: &mut Ui, id: Id) {
        let renderer = &mut self.values.renderer;
        field(ui, tr("Renderer:"), |ui| {
            let selected = RENDERERS
                .iter()
                .position(|(_, token)| *token == renderer.as_str())
                .unwrap_or(0);
            let names = RENDERERS.iter().map(|(name, _)| tr(name));
            let label = tr("Renderer");
            if let Some(i) = choice(ui, id.with("renderer"), label, names, Some(selected), "") {
                *renderer = RENDERERS[i].1.to_owned();
            }
        });
        // These two windows are not implemented on desktop either.
        dialog::enabled_ui(ui, false, |ui| {
            ui.horizontal_wrapped(|ui| {
                let _ = dialog::button(ui, tr("Options..."), 110.0);
                let _ = dialog::button(ui, tr("About..."), 110.0);
            });
        });
        note(ui, tr(RENDERER_HELP));
        let (about, lists) = renderer_notes(renderer);
        ui.label(tr(about));
        if let Some((enabled, disabled)) = lists {
            for (title, text) in [("Enabled", enabled), ("Disabled", disabled)] {
                section(ui, tr(title));
                ui.add(egui::Label::new(tr(text)).wrap());
            }
        }
    }
}

fn timecodes(ui: &mut Ui, v: &mut Values) {
    let fps = v.fps;
    let drop = widgets::supports_drop_frame(fps) && v.drop_frame;
    let start = (MAX_START_S * fps) as i64;
    let length = (MAX_DURATION_S * fps) as i64;
    let edit = |ui: &mut Ui, key, name, frames: &mut i64, range| {
        let field = fields::timecode_edit(ui, Id::new(key), frames, fps, drop, range, name);
        let time = widgets::TimeFormat::timecode_drop(fps, drop).format(*frames);
        note(
            ui,
            tr("is {time}  Base {base}")
                .replace("{time}", &time)
                .replace("{base}", &widgets::timecode_base(fps).to_string()),
        );
        field.changed()
    };
    field(ui, tr("Start Timecode:"), |ui| {
        let mut frames = v.frames(v.start);
        let range = (-start, start);
        if edit(ui, "cs.start", tr("Start Timecode"), &mut frames, range) {
            v.start = v.time(frames);
        }
    });
    field(ui, tr("Duration:"), |ui| {
        let mut frames = v.frames(v.duration).max(1);
        if edit(ui, "cs.duration", tr("Duration"), &mut frames, (1, length)) {
            v.duration = v.time(frames);
        }
    });
}

/// Give the value its own row on narrow phones. A wide sheet can afford a
/// label column; its height is still measured, including any wrapped text.
fn field(ui: &mut Ui, label: &str, add: impl FnOnce(&mut Ui)) {
    if ui.available_width() < 460.0 {
        ui.label(label);
        add(ui);
    } else {
        ui.horizontal(|ui| {
            ui.add_sized([170.0, HIT], egui::Label::new(label).wrap());
            ui.vertical(add);
        });
    }
}

fn numeric(ui: &mut Ui, label: &str, Number(value, range, unit, name): Number<'_>) -> bool {
    ui.label(tr(label));
    let number = HotNumber::new(value)
        .range(range)
        .decimals(0)
        .suffix(unit)
        .field_width(ui.available_width().min(136.0))
        .label(tr(name));
    ui.add(number).changed()
}

fn choice<'a>(
    ui: &mut Ui,
    id: Id,
    label: &str,
    names: impl Iterator<Item = &'a str>,
    selected: Option<usize>,
    fallback: &str,
) -> Option<usize> {
    let items: Vec<_> = names.map(Some).collect();
    let current = selected.map_or(fallback, |i| items[i].unwrap_or_default());
    let width = ui.available_width();
    widgets::list_dropdown(ui, id, current, selected, &items, width, label)
}
