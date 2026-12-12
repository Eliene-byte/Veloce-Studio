//! Antes / Depois on the Program monitor: a vertical divider over the picture. The original sits left of it and the
//! result right of it. The divider is dragged over `0.0..=1.0` of the picture's width, in real time.
//!
//! The geometry (clamping, divider position, pointer mapping) is plain `f32` arithmetic and is tested on its own.
//! The state lives in egui's temporary data, so the monitor needs no new field.

use egui::{Color32, Id, Pos2, Rect, Sense, Stroke};

const STATE_ID: &str = "program-monitor-compare";
const GRIP: f32 = 14.0;
const HANDLE_RADIUS: f32 = 6.0;
const LINE_WIDTH: f32 = 2.0;

/// The comparator's state: whether it is on, and the divider's place as a share of the picture's width.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Compare {
    pub on: bool,
    pub split: f32,
}

impl Default for Compare {
    fn default() -> Self {
        Self { on: false, split: 0.5 }
    }
}

/// Keeps a split position in `0.0..=1.0`. A non-finite value becomes the centre.
pub fn clamp_split(v: f32) -> f32 {
    if v.is_finite() { v.clamp(0.0, 1.0) } else { 0.5 }
}

/// The x coordinate of the divider inside `area`.
pub fn divider_x(area: Rect, split: f32) -> f32 {
    area.left() + area.width() * clamp_split(split)
}

/// The split position a pointer at `x` gives inside `area`. An area with no width keeps the centre.
pub fn split_at(area: Rect, x: f32) -> f32 {
    if area.width() > 0.0 { clamp_split((x - area.left()) / area.width()) } else { 0.5 }
}

/// The state the monitor stored last, or the default (off, centred).
pub fn load(ctx: &egui::Context) -> Compare {
    ctx.data(|d| d.get_temp::<Compare>(Id::new(STATE_ID))).unwrap_or_default()
}

/// Stores `state` for the next frames.
pub fn store(ctx: &egui::Context, state: Compare) {
    ctx.data_mut(|d| d.insert_temp(Id::new(STATE_ID), state));
}

/// Draws the divider over `area` when the comparator is on, and applies a drag to it. Returns the state after
/// this frame. Nothing is drawn or stored when the comparator is off or `area` has no width.
pub fn divider(ui: &mut egui::Ui, area: Rect) -> Compare {
    let mut state = load(ui.ctx());
    if !state.on || area.width() <= 0.0 {
        return state;
    }
    let x = divider_x(area, state.split);
    let grip = Rect::from_min_max(Pos2::new(x - GRIP / 2.0, area.top()), Pos2::new(x + GRIP / 2.0, area.bottom()));
    let response = ui.interact(grip, Id::new(STATE_ID).with("grip"), Sense::drag());
    if response.dragged()
        && let Some(pointer) = response.interact_pointer_pos()
    {
        state.split = split_at(area, pointer.x);
    }
    let x = divider_x(area, state.split);
    let painter = ui.painter_at(area);
    painter.line_segment([Pos2::new(x, area.top()), Pos2::new(x, area.bottom())], Stroke::new(LINE_WIDTH, Color32::WHITE));
    painter.circle_filled(Pos2::new(x, area.center().y), HANDLE_RADIUS, Color32::WHITE);
    store(ui.ctx(), state);
    state
}

#[cfg(test)]
mod tests {
    use super::*;

    fn area() -> Rect {
        Rect::from_min_max(Pos2::new(100.0, 20.0), Pos2::new(500.0, 320.0))
    }

    #[test]
    fn split_is_clamped_to_the_unit_range() {
        assert_eq!(clamp_split(-0.3), 0.0);
        assert_eq!(clamp_split(1.7), 1.0);
        assert_eq!(clamp_split(0.25), 0.25);
        assert_eq!(clamp_split(f32::NAN), 0.5);
        assert_eq!(clamp_split(f32::INFINITY), 0.5);
    }

    #[test]
    fn divider_sits_at_the_split_share_of_the_width() {
        assert_eq!(divider_x(area(), 0.0), 100.0);
        assert_eq!(divider_x(area(), 0.5), 300.0);
        assert_eq!(divider_x(area(), 1.0), 500.0);
        assert_eq!(divider_x(area(), 9.0), 500.0);
    }

    #[test]
    fn pointer_maps_back_to_a_clamped_split() {
        assert_eq!(split_at(area(), 100.0), 0.0);
        assert_eq!(split_at(area(), 400.0), 0.75);
        assert_eq!(split_at(area(), 800.0), 1.0);
        assert_eq!(split_at(area(), -50.0), 0.0);
    }

    #[test]
    fn zero_width_area_keeps_the_centre() {
        let flat = Rect::from_min_max(Pos2::new(10.0, 0.0), Pos2::new(10.0, 40.0));
        assert_eq!(split_at(flat, 99.0), 0.5);
    }

    #[test]
    fn default_is_off_and_centred() {
        let d = Compare::default();
        assert!(!d.on);
        assert_eq!(d.split, 0.5);
    }
}
