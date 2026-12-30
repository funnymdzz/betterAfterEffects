//! Pure geometry for the Android workbench.
//!
//! This module deliberately does not depend on egui (or on the rest of BAE).  The
//! activity can change the IME inset while a frame is being drawn, but the device
//! orientation must still be taken from the window before that inset is applied.
//! Keeping that decision here also makes the small-screen cases deterministic and
//! easy to exercise with `rustc --edition 2024 --test`.

/// The two presentation directions used by the touch workbench.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Orientation {
    Portrait,
    Landscape,
}

/// A rectangle in window-relative points.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rect {
    pub left: f32,
    pub top: f32,
    pub right: f32,
    pub bottom: f32,
}

impl Rect {
    const fn empty() -> Self {
        Self {
            left: 0.0,
            top: 0.0,
            right: 0.0,
            bottom: 0.0,
        }
    }

    const fn new(left: f32, top: f32, right: f32, bottom: f32) -> Self {
        Self {
            left,
            top,
            right,
            bottom,
        }
    }

    /// Width, never negative even for an intentionally hidden pane.
    pub fn width(self) -> f32 {
        (self.right - self.left).max(0.0)
    }

    /// Height, never negative even for an intentionally hidden pane.
    pub fn height(self) -> f32 {
        (self.bottom - self.top).max(0.0)
    }

    pub fn is_empty(self) -> bool {
        self.width() <= f32::EPSILON || self.height() <= f32::EPSILON
    }
}

/// All panes needed by the touch shell for one frame.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct WorkbenchLayout {
    pub orientation: Orientation,
    /// True while the keyboard inset is being applied.
    pub keyboard_open: bool,
    /// The part of the window available to the workbench after the IME inset.
    pub content: Rect,
    /// Composition viewer, including its playback controls.
    pub canvas: Rect,
    /// The selected editor panel, before its fixed tab strip.
    pub editor: Rect,
    /// The four fixed panel tabs.
    pub tabs: Rect,
    /// The bottom strip inside the composition viewer.  The viewer owns its
    /// controls; this rectangle documents the space they are guaranteed to have.
    pub transport: Rect,
    /// False when the preview is hidden to leave usable editing rows.
    pub show_canvas: bool,
}

const BAR: f32 = 52.0;
const HIT: f32 = 48.0;
const CANVAS_EXTRA: f32 = 72.0;
const LANDSCAPE_SHARE: f32 = 0.445;

fn finite(value: f32) -> f32 {
    if value.is_finite() {
        value.max(0.0)
    } else {
        0.0
    }
}

/// Calculate a touch workbench layout.
///
/// `width` and `height` are the window dimensions *before* subtracting the IME
/// inset.  `mode` is the existing touch expansion state (`0` normal, `1` canvas,
/// `2` panel).  Render Queue keeps the existing behaviour of replacing the
/// preview with the queue panel.  No state is stored here, so rotation and IME
/// changes cannot discard the selected panel or project.
pub fn calculate(
    width: f32,
    height: f32,
    ime_height: f32,
    mode: u8,
    render_queue: bool,
) -> WorkbenchLayout {
    let width = finite(width);
    let height = finite(height);
    let ime_height = finite(ime_height).min(height);
    let orientation = if width >= height {
        Orientation::Landscape
    } else {
        Orientation::Portrait
    };
    let content = Rect::new(0.0, 0.0, width, height - ime_height);
    let keyboard_open = ime_height > 0.0;

    // Keep the old expansion semantics.  In particular, a queue opened while a
    // panel is expanded remains a panel view; only the shell decides when to
    // clear the expansion mode.
    let show_canvas = mode != 2 && !render_queue;
    let mut canvas = Rect::empty();
    let mut editor = Rect::empty();
    let mut tabs = Rect::empty();

    if mode == 1 {
        if show_canvas {
            canvas = content;
        }
    } else if show_canvas && matches!(orientation, Orientation::Landscape) {
        let split = (width * LANDSCAPE_SHARE).clamp(0.0, width);
        canvas = Rect::new(0.0, 0.0, split, content.bottom);
        editor = Rect::new(split.min(width), 0.0, width, content.bottom);
    } else if show_canvas {
        // Portrait puts the viewer above the editor.  Keep the playback bar and
        // two full touch rows in the editor whenever there is room.  On a short
        // IME-resized window the preview disappears instead of producing a
        // negative or unusably thin editor rectangle.
        let canvas_min = (BAR + CANVAS_EXTRA).min(content.height());
        let editor_min = (BAR + HIT * 2.0).min(content.height());
        let threshold = canvas_min + editor_min + if keyboard_open { HIT } else { 0.0 };
        if content.height() >= threshold && width > 0.0 {
            let wanted = content.height() * if keyboard_open { 0.34 } else { 0.42 };
            let max_canvas = (content.height() - editor_min).max(0.0);
            let canvas_height = wanted.clamp(canvas_min, max_canvas);
            canvas = Rect::new(0.0, 0.0, width, canvas_height);
            editor = Rect::new(
                0.0,
                canvas_height.min(content.bottom),
                width,
                content.bottom,
            );
        } else {
            editor = content;
        }
    } else if mode != 1 {
        // Render Queue and the panel-expanded mode both get the whole content
        // rect.  This is also the safe fallback for a zero-sized window.
        editor = content;
    }

    if mode != 1 && !editor.is_empty() {
        let tab_height = BAR.min(editor.height());
        tabs = Rect::new(
            editor.left,
            editor.bottom - tab_height,
            editor.right,
            editor.bottom,
        );
    }

    if show_canvas && !canvas.is_empty() {
        let transport_height = BAR.min(canvas.height());
        let transport = Rect::new(
            canvas.left,
            canvas.bottom - transport_height,
            canvas.right,
            canvas.bottom,
        );
        WorkbenchLayout {
            orientation,
            keyboard_open,
            content,
            canvas,
            editor,
            tabs,
            transport,
            show_canvas,
        }
    } else {
        WorkbenchLayout {
            orientation,
            keyboard_open,
            content,
            canvas,
            editor,
            tabs,
            transport: Rect::empty(),
            show_canvas,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn portrait_keeps_canvas_and_two_edit_rows_at_phone_sizes() {
        for (width, height) in [(320.0, 640.0), (360.0, 800.0), (412.0, 915.0)] {
            let layout = calculate(width, height, 0.0, 0, false);
            assert_eq!(layout.orientation, Orientation::Portrait);
            assert!(layout.show_canvas);
            assert!(layout.canvas.height() >= BAR + CANVAS_EXTRA);
            assert!(layout.editor.height() >= BAR + HIT * 2.0);
            assert_eq!(layout.tabs.height(), BAR);
            assert!(layout.transport.height() <= BAR);
            assert!(layout.canvas.bottom <= layout.tabs.top);
        }
    }

    #[test]
    fn landscape_stays_at_the_existing_ratio_even_when_keyboard_is_open() {
        let layout = calculate(800.0, 400.0, 280.0, 0, false);
        assert_eq!(layout.orientation, Orientation::Landscape);
        assert!(layout.keyboard_open);
        assert!((layout.canvas.width() / 800.0 - LANDSCAPE_SHARE).abs() < 0.001);
        assert!((layout.editor.width() / 800.0 - 0.555).abs() < 0.001);
    }

    #[test]
    fn keyboard_hides_preview_when_no_editing_room_remains() {
        let layout = calculate(320.0, 640.0, 360.0, 0, false);
        assert_eq!(layout.orientation, Orientation::Portrait);
        assert!(layout.keyboard_open);
        assert!(!layout.show_canvas || layout.canvas.is_empty());
        assert!(layout.editor.width() <= 320.0);
        assert!(layout.editor.height() >= 0.0);
        assert!(layout.tabs.left >= 0.0);
    }

    #[test]
    fn expansion_and_queue_keep_their_existing_single_pane_states() {
        let canvas = calculate(360.0, 800.0, 0.0, 1, false);
        assert!(canvas.show_canvas);
        assert_eq!(canvas.canvas, canvas.content);
        assert!(canvas.editor.is_empty());
        assert!(canvas.tabs.is_empty());

        let queue = calculate(360.0, 800.0, 0.0, 0, true);
        assert!(!queue.show_canvas);
        assert!(queue.canvas.is_empty());
        assert_eq!(queue.editor, queue.content);
        assert_eq!(queue.tabs.height(), BAR);
    }

    #[test]
    fn ime_does_not_change_orientation_and_rects_never_go_negative() {
        for (width, height, ime) in [
            (320.0, 640.0, 700.0),
            (640.0, 320.0, 700.0),
            (0.0, 0.0, 4.0),
        ] {
            let layout = calculate(width, height, ime, 0, false);
            let expected = if width >= height {
                Orientation::Landscape
            } else {
                Orientation::Portrait
            };
            assert_eq!(layout.orientation, expected);
            for rect in [
                layout.content,
                layout.canvas,
                layout.editor,
                layout.tabs,
                layout.transport,
            ] {
                assert!(rect.width() >= 0.0);
                assert!(rect.height() >= 0.0);
                assert!(rect.right >= rect.left);
                assert!(rect.bottom >= rect.top);
            }
        }
    }
}
