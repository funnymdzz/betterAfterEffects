//! Geometry shared by Android sheets. Kept independent of the platform glue
//! so portrait, landscape and keyboard edge cases can be tested on desktop.

use egui::Rect;

pub(super) fn viewport(mut screen: Rect, ime: f32) -> Rect {
    screen.max.y -= ime.clamp(0.0, (screen.height() - 96.0).max(0.0));
    screen
}

#[derive(Clone, Copy)]
pub(super) struct Actions {
    pub stacked: bool,
    pub pinned: bool,
    pub width: f32,
    pub height: f32,
}

impl Actions {
    pub fn new(width: f32, room: f32, longest: f32, hit: f32) -> Self {
        let half = ((width - 8.0) / 2.0).floor();
        let stacked = half < longest.max(hit);
        let height = if stacked { 2.0 * hit + 8.0 } else { hit };
        Self {
            stacked,
            // Leave at least one usable row for the scrollable body. If a
            // label itself wraps, let the flow measure it instead of clipping.
            pinned: room >= height + hit + 8.0 && longest <= width,
            width: if stacked { width } else { half },
            height,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui::{pos2, vec2};

    #[test]
    fn keyboard_respects_the_content_origin_and_never_grows_the_window() {
        let screen = Rect::from_min_size(pos2(4.0, 28.0), vec2(640.0, 332.0));
        let room = viewport(screen, 196.0);
        assert_eq!(room.min, screen.min);
        assert_eq!(room.height(), 136.0);
        assert_eq!(viewport(screen, 1000.0).height(), 96.0);
        assert_eq!(viewport(screen, 0.0), screen);
        let tiny = screen.with_max_y(88.0);
        assert_eq!(viewport(tiny, 1000.0), tiny);
    }

    #[test]
    fn actions_stack_for_long_labels_and_scroll_if_the_body_would_disappear() {
        let narrow = Actions::new(296.0, 480.0, 182.0, 48.0);
        assert!(narrow.stacked && narrow.pinned);
        assert_eq!(narrow.width, 296.0);
        assert_eq!(narrow.height, 104.0);
        let wide = Actions::new(551.0, 200.0, 182.0, 48.0);
        assert!(!wide.stacked && wide.pinned);
        assert!(wide.width * 2.0 + 8.0 <= 551.0);
        assert!(!Actions::new(551.0, 84.0, 80.0, 48.0).pinned);
        assert!(!Actions::new(296.0, 480.0, 305.0, 48.0).pinned);
    }
}
