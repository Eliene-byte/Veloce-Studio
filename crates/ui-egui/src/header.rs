//! The header bar in the CapCut layout: Home, Undo and Redo at the start; the document title centred, with
//! its save state; the preview quality, Export and full screen at the end. The Premiere mode tabs, the workspace
//! switcher, Discord and the quick actions are gone. The progress of a job shows in the status bar.

use std::cell::RefCell;

use craft::behavior::IconId;
use craft::menu::MenuBarUi;
use craft::theme::variant::Tone;
use craft::theme::{CustomVariant, Emphasis, Tokens, VariantLook};
use craft::ui::buttons::button::ButtonStyleKey;
use craft::ui::buttons::{Button, IconButton};
use craft::ui::contract::{BodyCx, Props as _, Show as _, clicked};
use craft::ui::shell::{Title, TitleBar, TitleCentre};
use craft::ui::style::{GlyphRole, Variant};

use crate::VeloceApp;
use crate::capcut::{ACCENT, PreviewQuality, TEXT_DIM};
use crate::state::Mode;

/// The Exportar button: solid in the CapCut cyan (#00E5FF, the theme's accent), with dark text.
const EXPORT_PILL: CustomVariant = CustomVariant::new::<ButtonStyleKey>("veloce.export-pill", export_pill);

fn export_pill(tokens: &Tokens) -> VariantLook {
    VariantLook::of(Emphasis::Solid, Tone::Accent, tokens)
}

/// Draws the header in the title slot. The window's caption buttons and move band are the title bar's.
pub fn show(app: &mut VeloceApp, ui: &mut egui::Ui, _cx: &mut BodyCx<'_>) {
    let title = Title::new(app.document_title());
    let project_open = app.project_open();
    // Both title-bar closures edit the app, one after the other, so the app sits in a cell.
    let app = RefCell::new(app);
    let bar = TitleBar::new().title_when_native().title_centre(TitleCentre::Gap).popups_below().show_titled(
        ui,
        title,
        |ui, _| {
            let mut guard = app.borrow_mut();
            let app: &mut VeloceApp = &mut guard;
            start_actions(app, ui, project_open);
        },
        |ui, _| {
            let mut guard = app.borrow_mut();
            let app: &mut VeloceApp = &mut guard;
            end_actions(app, ui, project_open);
        },
    );
    // The bar only reports its Close button. The close goes the way of File ▸ Exit, so unsaved changes ask first.
    if bar.close_requested {
        ui.ctx().send_viewport_cmd(egui::ViewportCommand::Close);
    }
    // Keep the full command catalog visible as a compact application menu, below the title bar.
    // The same model also feeds native menus, shortcuts and automation; this only restores its desktop presentation.
    if app.borrow().ui.show_menu_bar {
        MenuBarUi::new(&app.borrow().menu_bar).show(ui);
    }
}

/// Início, Desfazer and Refazer.
fn start_actions(app: &mut VeloceApp, ui: &mut egui::Ui, project_open: bool) {
    let home = app.ui.mode == Mode::Home;
    let house = IconButton::new(IconId::new("home"))
        .label("Início".to_string())
        .tooltip("Início".to_string())
        .selected(home)
        .glyphs(GlyphRole::Header)
        .automation_key("header.home")
        .show(ui);
    if clicked(&house) {
        app.set_mode(Mode::Home);
    }
    let undo = IconButton::new(IconId::new("undo"))
        .label("Desfazer".to_string())
        .tooltip("Desfazer".to_string())
        .enabled(project_open && app.session.is_enabled("edit.undo"))
        .glyphs(GlyphRole::Header)
        .automation_key("header.undo")
        .show(ui);
    if clicked(&undo) {
        let _ = app.session.execute("edit.undo", serde_json::json!({}));
    }
    let redo = IconButton::new(IconId::new("redo"))
        .label("Refazer".to_string())
        .tooltip("Refazer".to_string())
        .enabled(project_open && app.session.is_enabled("edit.redo"))
        .glyphs(GlyphRole::Header)
        .automation_key("header.redo")
        .show(ui);
    if clicked(&redo) {
        let _ = app.session.execute("edit.redo", serde_json::json!({}));
    }
}

/// The save state, the quality selector, Exportar and full screen.
fn end_actions(app: &mut VeloceApp, ui: &mut egui::Ui, project_open: bool) {
    if project_open {
        save_state(app, ui);
    }
    quality_selector(app, ui);
    let export = Button::new("Exportar")
        .icon(IconId::new("export"))
        .variant(Variant::Custom(EXPORT_PILL))
        .tooltip("Exportar".to_string())
        .automation_key("header.export")
        .show(ui);
    if clicked(&export) {
        app.set_mode(Mode::Export);
    }
    let ctx = ui.ctx().clone();
    let full = IconButton::new(IconId::new("fullscreen"))
        .label("Tela cheia".to_string())
        .tooltip("Tela cheia".to_string())
        .glyphs(GlyphRole::Header)
        .automation_key("header.fullscreen")
        .show(ui);
    if clicked(&full) {
        let fullscreen = ctx.input(|i| i.viewport().fullscreen.unwrap_or(false));
        ctx.send_viewport_cmd(egui::ViewportCommand::Fullscreen(!fullscreen));
    }
}

/// "Salvo" when the project has no unsaved changes, else "Não salvo".
fn save_state(app: &VeloceApp, ui: &mut egui::Ui) {
    let (text, color) = if app.session.is_dirty() { ("Não salvo", TEXT_DIM) } else { ("Salvo", ACCENT) };
    ui.label(egui::RichText::new(text).color(color));
}

/// The preview quality, 1/1, 1/2 and 1/4, the chosen one lit.
fn quality_selector(app: &mut VeloceApp, ui: &mut egui::Ui) {
    let current = app.ui.preview_quality;
    for quality in PreviewQuality::ALL {
        let response = ui.selectable_label(quality == current, quality.label()).on_hover_text("Qualidade de pré-visualização");
        if response.clicked() {
            app.set_preview_quality(quality);
        }
    }
}
