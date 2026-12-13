//! O conjunto de ícones vetoriais do Veloce Studio, redesenhado no estilo visual do CapCut
//! Desktop (viewBox 24×24, traço 1.75 com pontas e juntas arredondadas, `currentColor` — o
//! acento #00E5FF do tema tinge a silhueta quando o controle está ativo).
//!
//! Os documentos vivem em `assets/icons/` e são embutidos no binário aqui, registrados no
//! catálogo de ícones do framework (`register_app_icons`) antes da primeira passada de UI.
//! Doze nomes desta lista já são significados do catálogo embutido (play, pause, undo, redo,
//! link, unlink, marker, audio, text, split, step_back, step_forward) e o registro os recusa
//! com uma linha de log — para esses, a mesma arte entra como `veloce_*` e é o nome que os
//! pontos de UI do app usam. Os demais quinze entram com o nome puro.

use craft::ui::primitives::{AppIcons, register_app_icons};
use std::sync::Once;

/// A arte CapCut do Veloce Studio, com o traço próprio dos documentos (1.75).
pub static CAPCUT: AppIcons = AppIcons::new(
    "veloce.capcut",
    Some(1.75),
    &[
        // Barra de abas da Biblioteca (esquerda).
        ("media", include_bytes!("../../../assets/icons/media.svg")),
        ("veloce_back", include_bytes!("../../../assets/icons/back.svg")),
        ("veloce_forward", include_bytes!("../../../assets/icons/forward.svg")),
        ("veloce_up", include_bytes!("../../../assets/icons/up.svg")),
        ("veloce_list", include_bytes!("../../../assets/icons/list.svg")),
        ("veloce_grid", include_bytes!("../../../assets/icons/grid.svg")),
        ("veloce_settings", include_bytes!("../../../assets/icons/settings.svg")),
        ("audio", include_bytes!("../../../assets/icons/audio.svg")),
        ("text", include_bytes!("../../../assets/icons/text.svg")),
        ("stickers", include_bytes!("../../../assets/icons/stickers.svg")),
        ("effects", include_bytes!("../../../assets/icons/effects.svg")),
        ("transitions", include_bytes!("../../../assets/icons/transitions.svg")),
        ("filters", include_bytes!("../../../assets/icons/filters.svg")),
        ("adjust", include_bytes!("../../../assets/icons/adjust.svg")),
        ("presets", include_bytes!("../../../assets/icons/presets.svg")),
        // Toolbar da Timeline.
        ("select", include_bytes!("../../../assets/icons/select.svg")),
        ("split", include_bytes!("../../../assets/icons/split.svg")),
        ("delete", include_bytes!("../../../assets/icons/delete.svg")),
        ("undo", include_bytes!("../../../assets/icons/undo.svg")),
        ("redo", include_bytes!("../../../assets/icons/redo.svg")),
        ("freeze", include_bytes!("../../../assets/icons/freeze.svg")),
        ("reverse", include_bytes!("../../../assets/icons/reverse.svg")),
        ("mirror", include_bytes!("../../../assets/icons/mirror.svg")),
        ("magnet", include_bytes!("../../../assets/icons/magnet.svg")),
        ("link", include_bytes!("../../../assets/icons/link.svg")),
        ("unlink", include_bytes!("../../../assets/icons/unlink.svg")),
        ("marker", include_bytes!("../../../assets/icons/marker.svg")),
        // Transporte do Player.
        ("play", include_bytes!("../../../assets/icons/play.svg")),
        ("pause", include_bytes!("../../../assets/icons/pause.svg")),
        ("step_back", include_bytes!("../../../assets/icons/step_back.svg")),
        ("step_forward", include_bytes!("../../../assets/icons/step_forward.svg")),
        ("fullscreen", include_bytes!("../../../assets/icons/fullscreen.svg")),
        ("scopes", include_bytes!("../../../assets/icons/scopes.svg")),
        // Apelidos `veloce_*` dos doze nomes que o catálogo embutido já declara: mesma arte,
        // chamada pelos pontos de UI do Veloce Studio.
        ("veloce_audio", include_bytes!("../../../assets/icons/audio.svg")),
        ("veloce_text", include_bytes!("../../../assets/icons/text.svg")),
        ("veloce_split", include_bytes!("../../../assets/icons/split.svg")),
        ("veloce_undo", include_bytes!("../../../assets/icons/undo.svg")),
        ("veloce_redo", include_bytes!("../../../assets/icons/redo.svg")),
        ("veloce_link", include_bytes!("../../../assets/icons/link.svg")),
        ("veloce_unlink", include_bytes!("../../../assets/icons/unlink.svg")),
        ("veloce_marker", include_bytes!("../../../assets/icons/marker.svg")),
        ("veloce_play", include_bytes!("../../../assets/icons/play.svg")),
        ("veloce_pause", include_bytes!("../../../assets/icons/pause.svg")),
        ("veloce_step_back", include_bytes!("../../../assets/icons/step_back.svg")),
        ("veloce_step_forward", include_bytes!("../../../assets/icons/step_forward.svg")),
    ],
);

static INSTALL: Once = Once::new();

/// Registra o conjunto no catálogo do processo, antes da primeira passada de UI. Idempotente
/// (as chamadas repetidas são um no-op dentro e fora do registro), segura contra pânico.
pub fn install() {
    INSTALL.call_once(|| register_app_icons(&CAPCUT));
}

#[cfg(test)]
mod tests {
    use super::*;
    use craft::behavior::cursor::IconId;
    use craft::ui::primitives::has_icon;

    /// Os nomes livres do conjunto resolvem no catálogo após o registro.
    #[test]
    fn the_capcut_set_registers_its_free_names() {
        install();
        for name in ["media", "stickers", "effects", "transitions", "filters", "adjust", "presets", "select", "delete", "freeze", "reverse", "mirror", "magnet", "fullscreen", "scopes"] {
            assert!(has_icon(&IconId::new(name)), "icon {name} is registered");
        }
    }

    /// Os apelidos dos nomes tomados pelo catálogo embutido também resolvem.
    #[test]
    fn the_alias_names_resolve_to_the_same_art() {
        install();
        for name in ["veloce_audio", "veloce_text", "veloce_split", "veloce_undo", "veloce_redo", "veloce_link", "veloce_unlink", "veloce_marker", "veloce_play", "veloce_pause", "veloce_step_back", "veloce_step_forward", "veloce_back", "veloce_forward", "veloce_up", "veloce_list", "veloce_grid", "veloce_settings"] {
            assert!(has_icon(&IconId::new(name)), "alias {name} is registered");
        }
    }
}
