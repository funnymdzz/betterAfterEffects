//! The Timeline while no comp is open (AE 26.2.1, issue #3005).

use super::*;
use bae_ui::theme::color;

/// The line between the layers and the time graph.
fn divider(h: &H) -> Vec<Rect> {
    let dark = h.painted_lines.iter().filter(|(_, c)| *c == color::APP_BG);
    dark.map(|(r, _)| *r).collect()
}

/// From where to where the ground of the time graph is painted, below the ruler.
fn grounds(h: &H) -> Vec<(f32, f32)> {
    let fills = h.painted_fills.iter();
    let ground = fills.filter(|(r, c)| *c == color::TIMELINE_BG && r.top() >= 51.0);
    ground.map(|(r, _)| (r.left(), r.right())).collect()
}

/// Everything of the panel is there but numbers and layers.
#[test]
fn the_timeline_without_a_comp_has_its_titles_and_ruler() {
    let mut h = H::new();
    h.stage = Stage::new();
    let mut tl = TimelinePanel::default();
    h.painted_text = Some(Vec::new());
    for _ in 0..2 {
        h.frame(&mut tl, Vec::new(), Modifiers::NONE);
    }
    let texts: Vec<&str> = {
        let all = h.painted_text.as_ref().unwrap();
        all.iter().map(|(text, _)| text.as_str()).collect()
    };
    for title in ["#", "Source Name", "Parent & Link", "Frame Render Time:"] {
        assert!(texts.contains(&title), "{title}: {texts:?}");
    }
    let digits = texts
        .iter()
        .filter(|t| t.contains(|c: char| c.is_ascii_digit()));
    let digits: Vec<_> = digits.collect();
    assert_eq!(digits.len(), 1, "only the time a frame took: {digits:?}");
    // 16 ticks in equal steps, the first and the last below the navigator's ends.
    let lines = h.painted_lines.iter();
    let ticks: Vec<f32> = lines
        .filter(|(r, c)| *c == color::TEXT && r.height() == 6.0)
        .map(|(r, _)| r.left())
        .collect();
    assert_eq!(ticks.len(), 16, "{:?}", h.painted_lines);
    let step = (ticks[15] - ticks[0]) / 15.0;
    for (i, x) in ticks.iter().enumerate() {
        assert!((x - ticks[0] - step * i as f32).abs() < 0.01);
    }
    let [line] = divider(&h)[..] else {
        panic!("{:?}", h.painted_lines);
    };
    assert_eq!((line.top(), line.bottom()), (51.0, 781.0));
    assert!(line.left() < ticks[0] && ticks[0] - line.left() < 10.0);
    assert_eq!(grounds(&h), [(ticks[0], ticks[15])]);
    // There is nothing to zoom, and the buttons of the columns work.
    let zoom = pos2(line.left() + 60.0, 790.5);
    h.click(&mut tl, zoom, Modifiers::NONE);
    let shown = |tl: &TimelinePanel| tl.columns.visible(super::super::Column::Switches);
    let before = shown(&tl);
    let pane = tl.last_panes[0].unwrap().center();
    h.click(&mut tl, pane, Modifiers::NONE);
    assert_ne!(shown(&tl), before);
}

/// With one it goes down past the layers, too, and the ground of the time graph is as wide as
/// the comp lasts, under the rows and below them.
#[test]
fn a_line_parts_the_layers_from_the_time_graph() {
    let mut h = H::new();
    let mut tl = TimelinePanel::default();
    h.painted_text = Some(Vec::new());
    h.frame(&mut tl, Vec::new(), Modifiers::NONE);
    let axis = tl.last_axis.unwrap();
    let [line] = divider(&h)[..] else {
        panic!("{:?}", h.painted_lines);
    };
    assert_eq!((line.top(), line.bottom()), (51.0, 781.0));
    assert_eq!(line.left(), axis.left - 1.5);
    let comp = (axis.x(Time::ZERO), axis.x(Time::from_seconds(10.0)));
    assert!(comp.0 > axis.left && comp.1 < axis.left + axis.width);
    assert_eq!(grounds(&h), [comp; 2]);
}
