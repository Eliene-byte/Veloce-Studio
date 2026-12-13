//! The Veloce edit layout: a compact, opaque, four-panel workspace inspired by CapCut Desktop.
//!
//! The media library, preview and inspector share the upper area; the timeline gets a larger lower area.
//! Panel proportions adapt to the available width so modest notebook displays keep the preview usable.
//! Existing panels and engine commands are reused: this module changes presentation, not project semantics.

use crate::VeloceApp;
use crate::capcut::{ACCENT, TEXT_DIM};
use craft::behavior::IconId;
use craft::ui::primitives::{IconSpec, paint_icon};
use craft::ui::runtime::env::Env;
use craft::ui::style::DataColor;
use crate::panels;
use egui::{Color32, Pos2, Rect, Stroke, Ui, Vec2};

/// The canvas behind the blocks (#0A0B0E).
const CANVAS: Color32 = Color32::from_rgb(0x0A, 0x0B, 0x0E);
/// Opaque panel fill: avoids backdrop blur and expensive transparency on integrated GPUs.
const GLASS: Color32 = Color32::from_rgb(0x1B, 0x1B, 0x1F);
/// Subtle one-pixel panel boundary.
const EDGE: Color32 = Color32::from_rgb(0x30, 0x30, 0x36);
/// Compact corner radius used by the editor's panels.
const RADIUS_BLOCK: f32 = 8.0;
/// Small, consistent separation between panels.
const GAP: f32 = 6.0;
/// Inner padding keeps more room for actual editing controls on small screens.
const INSET: f32 = 8.0;
/// CapCut-like balance: the upper workspace gets 64%; the timeline keeps the remaining 36%.
const UPPER_SHARE: f32 = 0.64;

/// The five panel rectangles of the layout.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Blocks {
    pub navigation: Rect,
    pub library: Rect,
    pub player: Rect,
    pub inspector: Rect,
    pub timeline: Rect,
}

/// Splits the body into navigation, library, preview, inspector and timeline regions. Sizes never go negative.
pub fn blocks(body: Rect) -> Blocks {
    // Never invert the work area when the window is smaller than the nominal panel margins.
    let inset = GAP.min(body.width().max(0.0) * 0.5).min(body.height().max(0.0) * 0.5);
    let area = body.shrink(inset);
    let usable_h = (area.height() - GAP).max(0.0);
    let upper_h = usable_h * UPPER_SHARE;
    let lower_h = usable_h - upper_h;
    let rail_w = 76.0_f32.min(area.width() * 0.11).max(52.0_f32.min(area.width()));
    let usable_w = (area.width() - rail_w - 3.0 * GAP).max(0.0);
    // Keep the preview dominant at every size. Narrow laptop windows give the library a little
    // more room for readable filenames; wide displays give most extra space to the preview.
    let (library_share, player_share) = if usable_w < 1_000.0 {
        (0.36, 0.39)
    } else if usable_w > 1_350.0 {
        (0.27, 0.49)
    } else {
        (0.30, 0.44)
    };
    let library_w = usable_w * library_share;
    let player_w = usable_w * player_share;
    let inspector_w = usable_w - library_w - player_w;
    let top = area.top();
    let navigation = Rect::from_min_size(Pos2::new(area.left(), top), Vec2::new(rail_w, upper_h));
    let library = Rect::from_min_size(Pos2::new(navigation.right() + GAP, top), Vec2::new(library_w, upper_h));
    let player = Rect::from_min_size(Pos2::new(library.right() + GAP, top), Vec2::new(player_w, upper_h));
    let inspector = Rect::from_min_size(Pos2::new(player.right() + GAP, top), Vec2::new(inspector_w, upper_h));
    let timeline = Rect::from_min_size(Pos2::new(area.left(), top + upper_h + GAP), Vec2::new(area.width(), lower_h));
    Blocks { navigation, library, player, inspector, timeline }
}

/// Draws the edit layout into `body`.
pub fn show(app: &mut VeloceApp, ui: &mut Ui, body: Rect) {
    ui.painter().rect_filled(body, 0.0, CANVAS);
    let b = blocks(body);
    block(ui, b.navigation, "capcut-navigation", |ui, _| navigation(app, ui));
    block(ui, b.library, "capcut-library", |ui, rect| library(app, ui, rect));
    block(ui, b.player, "capcut-player", |ui, rect| {
        panels::monitor::show(app, ui, rect, panels::monitor::Which::Program);
    });
    block(ui, b.inspector, "capcut-inspector", |ui, rect| inspector(app, ui, rect));
    block(ui, b.timeline, "capcut-timeline", |ui, rect| panels::timeline::show(app, ui, rect));
}

/// One glass block: the frame, then its content in a child ui inset by [`INSET`], clipped to the block.
fn block(ui: &mut Ui, rect: Rect, salt: &'static str, add: impl FnOnce(&mut Ui, Rect)) {
    let painter = ui.painter();
    painter.rect_filled(rect, RADIUS_BLOCK, GLASS);
    painter.rect_stroke(rect, RADIUS_BLOCK, Stroke::new(1.0, EDGE), egui::StrokeKind::Inside);
    let inner = rect.shrink(INSET);
    let mut child = ui.new_child(egui::UiBuilder::new().max_rect(inner).id_salt(salt));
    child.set_clip_rect(rect);
    add(&mut child, inner);
}

/// The tabs of the library block.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum LibraryTab {
    #[default]
    Media,
    Effects,
    Filters,
    Transitions,
    Text,
    Captions,
    Templates,
    Ai4k,
    Audio,
}

/// Search terms applied when a tool category is selected. These reuse the existing searchable preset library.
fn tab_search(tab: LibraryTab) -> Option<&'static str> {
    match tab {
        LibraryTab::Ai4k => Some("4K AI Ultra"),
        LibraryTab::Transitions => Some("transição"),
        LibraryTab::Filters => Some("filtro"),
        _ => None,
    }
}

/// The tabs of the inspector block.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum InspectorTab {
    #[default]
    Video,
    Color,
    Audio,
}

fn selected_library_tab(ui: &Ui) -> LibraryTab {
    ui.data(|d| d.get_temp::<LibraryTab>(egui::Id::new("capcut.library.tab"))).unwrap_or_default()
}

/// Compact CapCut-inspired tool rail. Each tool uses its own bundled SVG above the label;
/// selected and hovered states are painted locally, without allocating GPU textures per icon.
fn navigation(app: &mut VeloceApp, ui: &mut Ui) {
    let id = egui::Id::new("capcut.library.tab");
    let mut selected = selected_library_tab(ui);
    let mut activated = None;
    let env = Env::of(ui);
    ui.vertical_centered(|ui| {
        ui.add_space(4.0);
        for (tab, label, glyph) in [
            (LibraryTab::Media, "Mídia", "media"),
            (LibraryTab::Audio, "Áudio", "veloce_audio"),
            (LibraryTab::Text, "Texto", "veloce_text"),
            (LibraryTab::Captions, "Legendas", "veloce_text"),
            (LibraryTab::Templates, "Modelos", "presets"),
            (LibraryTab::Effects, "Efeitos", "effects"),
            (LibraryTab::Transitions, "Transições", "transitions"),
            (LibraryTab::Filters, "Filtros", "filters"),
            (LibraryTab::Ai4k, "4K AI", "adjust"),
        ] {
            let active = selected == tab;
            let width = ui.available_width().max(42.0);
            let (rect, response) = ui.allocate_exact_size(Vec2::new(width, 54.0), egui::Sense::click());
            let face = if active {
                Color32::from_rgb(0x2A, 0x2A, 0x32)
            } else if response.hovered() {
                Color32::from_rgb(0x24, 0x24, 0x2A)
            } else {
                Color32::TRANSPARENT
            };
            ui.painter().rect_filled(rect, 7.0, face);
            if active {
                let marker = Rect::from_min_size(rect.left_top() + egui::vec2(2.0, 9.0), Vec2::new(3.0, rect.height() - 18.0));
                ui.painter().rect_filled(marker, 2.0, ACCENT);
            }
            let ink = if active { ACCENT } else { TEXT_DIM };
            let icon = IconSpec::svg(IconId::new(glyph)).data_color(DataColor::new(ink));
            let icon_rect = Rect::from_center_size(
                Pos2::new(rect.center().x, rect.top() + 19.0),
                Vec2::splat(20.0),
            );
            paint_icon(ui.painter(), &env.tokens, env.direction, icon_rect, &icon);
            ui.painter().text(
                Pos2::new(rect.center().x, rect.top() + 41.0),
                egui::Align2::CENTER_CENTER,
                label,
                egui::FontId::proportional(10.5),
                ink,
            );
            if response.clicked() {
                selected = tab;
                activated = Some(tab);
            }
            response.on_hover_text(label);
        }
    });
    ui.data_mut(|d| d.insert_temp(id, selected));
    match activated {
        Some(LibraryTab::Captions) => app.ui.text_tab = "Captions".into(),
        Some(LibraryTab::Text) => app.ui.text_tab = "Graphics".into(),
        _ => {}
    }
    follow_tab_change(app, ui, id, selected);
}

fn library(app: &mut VeloceApp, ui: &mut Ui, rect: Rect) {
    let tab = selected_library_tab(ui);
    match tab {
        LibraryTab::Media => panels::media_browser::show(app, ui),
        LibraryTab::Effects | LibraryTab::Filters | LibraryTab::Transitions | LibraryTab::Ai4k => panels::effects::show(app, ui, rect),
        LibraryTab::Text | LibraryTab::Captions => panels::text::show(app, ui, rect),
        LibraryTab::Templates => panels::graphics_templates::essential_graphics(app, ui, rect),
        LibraryTab::Audio => panels::essential_sound::show(app, ui),
    }
}

/// On a change of library tab, apply only category-specific searches and never overwrite a query the user typed.

fn follow_tab_change(app: &mut VeloceApp, ui: &mut Ui, id: egui::Id, tab: LibraryTab) {
    let last_id = id.with("last");
    let last = ui.data(|d| d.get_temp::<LibraryTab>(last_id)).unwrap_or(tab);
    if last == tab {
        return;
    }
    ui.data_mut(|d| d.insert_temp(last_id, tab));
    if let Some(query) = tab_search(tab) {
        app.ui.effects_search = query.to_string();
    } else if let Some(previous_query) = tab_search(last)
        && app.ui.effects_search.trim().eq_ignore_ascii_case(previous_query)
    {
        app.ui.effects_search.clear();
    }
}

fn inspector(app: &mut VeloceApp, ui: &mut Ui, rect: Rect) {
    let tab = inspector_tab_row(ui, egui::Id::new("capcut.inspector.tab"));
    match tab {
        InspectorTab::Video => panels::effect_controls::show(app, ui, rect),
        InspectorTab::Color => panels::lumetri::show(app, ui, rect),
        InspectorTab::Audio => panels::essential_sound::show(app, ui),
    }
}

/// Inspector tabs with compact SVG symbols, matching the icon language of the tool rail.
fn inspector_tab_row(ui: &mut Ui, id: egui::Id) -> InspectorTab {
    let mut selected = ui.data(|d| d.get_temp::<InspectorTab>(id)).unwrap_or_default();
    let env = Env::of(ui);
    let width = (ui.available_width() / 3.0).max(1.0);
    ui.horizontal(|ui| {
        for (value, label, glyph) in [
            (InspectorTab::Video, "Vídeo", "media"),
            (InspectorTab::Color, "Cor", "adjust"),
            (InspectorTab::Audio, "Áudio", "veloce_audio"),
        ] {
            let active = value == selected;
            let (rect, response) = ui.allocate_exact_size(Vec2::new(width.min(ui.available_width().max(width)), 32.0), egui::Sense::click());
            let face = if active {
                Color32::from_rgb(0x2A, 0x2A, 0x32)
            } else if response.hovered() {
                Color32::from_rgb(0x24, 0x24, 0x2A)
            } else {
                Color32::TRANSPARENT
            };
            ui.painter().rect_filled(rect, 6.0, face);
            let ink = if active { ACCENT } else { TEXT_DIM };
            let icon_rect = Rect::from_center_size(
                Pos2::new(rect.left() + 13.0, rect.center().y),
                Vec2::splat(15.0),
            );
            let icon = IconSpec::svg(IconId::new(glyph)).data_color(DataColor::new(ink));
            paint_icon(ui.painter(), &env.tokens, env.direction, icon_rect, &icon);
            ui.painter().text(
                Pos2::new(icon_rect.right() + 5.0, rect.center().y),
                egui::Align2::LEFT_CENTER,
                label,
                egui::FontId::proportional(11.5),
                ink,
            );
            if response.clicked() {
                selected = value;
            }
            response.on_hover_text(label);
        }
    });
    ui.data_mut(|d| d.insert_temp(id, selected));
    selected
}

/// A row of selectable tabs. The chosen tab is kept in the ui's memory under `id`, so it survives frames.
fn tab_row<T>(ui: &mut Ui, id: egui::Id, options: &[(T, &str)], default: T) -> T
where
    T: Copy + PartialEq + Send + Sync + 'static,
{
    let mut selected = ui.data(|d| d.get_temp::<T>(id)).unwrap_or(default);
    ui.horizontal(|ui| {
        for (value, label) in options {
            let on = *value == selected;
            let text = egui::RichText::new(*label).color(if on { ACCENT } else { TEXT_DIM });
            if ui.selectable_label(on, text).clicked() {
                selected = *value;
            }
        }
    });
    ui.data_mut(|d| d.insert_temp(id, selected));
    selected
}

#[cfg(test)]
mod tests {
    use super::*;

    fn inside(outer: Rect, inner: Rect) -> bool {
        const EPS: f32 = 1e-3;
        inner.left() >= outer.left() - EPS
            && inner.right() <= outer.right() + EPS
            && inner.top() >= outer.top() - EPS
            && inner.bottom() <= outer.bottom() + EPS
    }

    #[test]
    fn blocks_stay_inside_the_body_and_do_not_overlap_horizontally() {
        let body = Rect::from_min_size(Pos2::new(0.0, 42.0), Vec2::new(1600.0, 900.0));
        let b = blocks(body);
        for r in [b.navigation, b.library, b.player, b.inspector, b.timeline] {
            assert!(inside(body, r), "block {r:?} leaves the body");
            assert!(r.width() >= 0.0 && r.height() >= 0.0);
        }
        assert!(inside(body, b.navigation));
        assert!(b.navigation.right() + GAP <= b.library.left() + 1e-3);
        assert!(b.library.right() + GAP <= b.player.left() + 1e-3);
        assert!(b.player.right() + GAP <= b.inspector.left() + 1e-3);
    }

    #[test]
    fn wide_displays_give_the_preview_more_room() {
        let body = Rect::from_min_size(Pos2::ZERO, Vec2::new(1600.0, 900.0));
        let b = blocks(body);
        let usable = b.library.width() + b.player.width() + b.inspector.width();
        assert!((b.library.width() / usable - 0.27).abs() < 1e-3);
        assert!((b.player.width() / usable - 0.49).abs() < 1e-3);
        assert!((b.inspector.width() / usable - 0.24).abs() < 1e-3);
        assert!(b.player.width() > b.library.width());
    }

    #[test]
    fn narrow_notebook_windows_keep_all_three_panels_inside_the_body() {
        let body = Rect::from_min_size(Pos2::ZERO, Vec2::new(1024.0, 768.0));
        let b = blocks(body);
        let usable = b.library.width() + b.player.width() + b.inspector.width();
        assert!((b.library.width() / usable - 0.36).abs() < 1e-3);
        assert!((b.player.width() / usable - 0.39).abs() < 1e-3);
        assert!((b.inspector.width() / usable - 0.25).abs() < 1e-3);
        assert!(inside(body, b.navigation) && inside(body, b.library) && inside(body, b.player) && inside(body, b.inspector) && inside(body, b.timeline));
    }

    #[test]
    fn the_upper_workspace_gets_sixty_four_percent_of_the_vertical_space() {
        let body = Rect::from_min_size(Pos2::ZERO, Vec2::new(1366.0, 768.0));
        let b = blocks(body);
        let available = b.library.height() + b.timeline.height();
        assert!((b.library.height() / available - 0.64).abs() < 1e-3);
    }

    #[test]
    fn the_timeline_takes_the_lower_band_below_the_upper_blocks() {
        let body = Rect::from_min_size(Pos2::ZERO, Vec2::new(1600.0, 900.0));
        let b = blocks(body);
        assert!(b.timeline.top() >= b.library.bottom());
        assert!(b.timeline.top() >= b.player.bottom());
        assert!(b.timeline.top() >= b.inspector.bottom());
    }

    #[test]
    fn a_tiny_body_never_yields_negative_sizes() {
        let body = Rect::from_min_size(Pos2::ZERO, Vec2::new(4.0, 4.0));
        let b = blocks(body);
        for r in [b.navigation, b.library, b.player, b.inspector, b.timeline] {
            assert!(r.width() >= 0.0 && r.height() >= 0.0);
        }
    }
}
