//! Sistema de design CapCut do Veloce Studio: o tema "Veloce CapCut" (paleta exata), a paleta
//! para desenho próprio (ícones, logo, cartões) e os controles de zona do layout de 4 zonas
//! (seletor de qualidade de pré-visualização, proporção do player, modo Ímã da timeline).
//!
//! O tema é instalado na biblioteca do theme store do suite (`<suite>/library/veloce.capcut.json`)
//! na abertura da loja ([`install_theme`]) e fixado como padrão em [`crate::appearance::defaults`].

use std::path::{Path, PathBuf};

/// O id do tema CapCut dentro do theme store (arquivo `library/<id>.json`).
pub const THEME_ID: &str = "veloce.capcut";

/// O tema "Veloce CapCut" no schema `craft-design-theme`, embutido no binário.
pub const THEME_JSON: &str = include_str!("../../../assets/themes/veloce-capcut.json");

// ---------------------------------------------------------------- paleta exata (para desenho próprio)

/// Fundo base da janela.
pub const BG: egui::Color32 = egui::Color32::from_rgb(0x12, 0x12, 0x14);
/// Painéis e cartões (cantos arredondados de 8 px).
pub const PANEL: egui::Color32 = egui::Color32::from_rgb(0x1B, 0x1B, 0x1F);
/// Superfície elevada / hover de botões.
pub const SURFACE: egui::Color32 = egui::Color32::from_rgb(0x25, 0x25, 0x2B);
/// Bordas e divisórias finas (1 px).
pub const BORDER: egui::Color32 = egui::Color32::from_rgb(0x2A, 0x2A, 0x32);
/// Destaque ativo (botão Exportar, abas ativas, playhead).
pub const ACCENT: egui::Color32 = egui::Color32::from_rgb(0x00, 0xE5, 0xFF);
/// Texto sobre o destaque, em negrito.
pub const ACCENT_TEXT: egui::Color32 = egui::Color32::from_rgb(0x0A, 0x0A, 0x0C);
/// Texto principal.
pub const TEXT: egui::Color32 = egui::Color32::from_rgb(0xF2, 0xF2, 0xF5);
/// Texto secundário e rótulos.
pub const TEXT_DIM: egui::Color32 = egui::Color32::from_rgb(0x8E, 0x8E, 0x98);
/// Fundo do canvas do player.
pub const PLAYER_BG: egui::Color32 = egui::Color32::from_rgb(0x0D, 0x0D, 0x0F);

/// Raio dos painéis e cartões, em px.
pub const RADIUS_PANEL: f32 = 8.0;
/// Raio dos botões, em px.
pub const RADIUS_BUTTON: f32 = 6.0;
/// Raio dos clipes da timeline, em px.
pub const RADIUS_CLIP: f32 = 4.0;

// ---------------------------------------------------------------- qualidade de pré-visualização

/// Qualidade de pré-visualização do player (Full 1/1, Half 1/2, Quarter 1/4): garante 60 FPS na
/// timeline mesmo com múltiplos efeitos aplicados, reduzindo a resolução renderizada.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum PreviewQuality {
    /// 1/1 — resolução cheia.
    #[default]
    Full,
    /// 1/2 — metade por eixo (um quarto dos pixels).
    Half,
    /// 1/4 — quarta parte por eixo (um dezesseis avos dos pixels).
    Quarter,
}

impl PreviewQuality {
    /// Todas as qualidades, em ordem do menu.
    pub const ALL: [PreviewQuality; 3] = [PreviewQuality::Full, PreviewQuality::Half, PreviewQuality::Quarter];

    /// O rótulo do seletor (`1/1`, `1/2`, `1/4`).
    pub fn label(self) -> &'static str {
        match self {
            PreviewQuality::Full => "1/1",
            PreviewQuality::Half => "1/2",
            PreviewQuality::Quarter => "1/4",
        }
    }

    /// A escala linear da resolução renderizada (1.0, 0.5, 0.25).
    pub fn scale(self) -> f32 {
        match self {
            PreviewQuality::Full => 1.0,
            PreviewQuality::Half => 0.5,
            PreviewQuality::Quarter => 0.25,
        }
    }
}

// ---------------------------------------------------------------- modo Ímã da timeline

/// O modo Ímã da timeline híbrida: `Magnetic` (padrão CapCut: clipes se atraem e lacunas fecham)
/// ou `Free` (padrão Premiere: posição livre, áudio desvinculado, camadas empilhadas).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum MagnetMode {
    /// Modo Ímã ON — atração automática, sem espaços vazios.
    #[default]
    Magnetic,
    /// Modo Ímã OFF — liberdade total de posicionamento.
    Free,
}

impl MagnetMode {
    /// O rótulo do botão de alternância.
    pub fn label(self) -> &'static str {
        match self {
            MagnetMode::Magnetic => "Ímã ON",
            MagnetMode::Free => "Ímã OFF",
        }
    }

    /// Alterna entre os dois modos.
    pub fn toggled(self) -> MagnetMode {
        match self {
            MagnetMode::Magnetic => MagnetMode::Free,
            MagnetMode::Free => MagnetMode::Magnetic,
        }
    }
}

// ---------------------------------------------------------------- instalação do tema

/// Instala o tema "Veloce CapCut" na biblioteca do theme store (`<suite>/library/`), de forma
/// idempotente: o arquivo só é reescrito quando o conteúdo difere. `suite_root` é o caminho do
/// theme store ([`SuiteDir::path`](craft::theme_store::SuiteDir)); sem caminho (apps isolados)
/// nada é gravado e o tema segue em memória. Qualquer erro de E/S é devolvido e registrado pelo
/// chamador, sem interromper a abertura do app (degradação graciosa).
pub fn install_theme(suite_root: Option<&Path>) -> std::io::Result<Option<PathBuf>> {
    let Some(root) = suite_root else {
        return Ok(None);
    };
    let library = root.join("library");
    std::fs::create_dir_all(&library)?;
    let path = library.join(format!("{THEME_ID}.json"));
    match std::fs::read(&path) {
        Ok(have) if have == THEME_JSON.as_bytes() => Ok(Some(path)),
        _ => {
            std::fs::write(&path, THEME_JSON.as_bytes())?;
            Ok(Some(path))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn theme_json_is_the_capcut_palette() {
        let v: serde_json::Value = serde_json::from_str(THEME_JSON).expect("o tema embutido é JSON válido");
        assert_eq!(v["id"], THEME_ID);
        assert_eq!(v["dark"]["surface.background"], "#121214");
        assert_eq!(v["dark"]["surface.panel"], "#1B1B1F");
        assert_eq!(v["dark"]["state.hover"], "#25252B");
        assert_eq!(v["dark"]["line.border"], "#2A2A32");
        assert_eq!(v["dark"]["accent.solid"], "#00E5FF");
        assert_eq!(v["dark"]["accent.strong"], "#0A0A0C");
        assert_eq!(v["dark"]["text.normal"], "#F2F2F5");
        assert_eq!(v["dark"]["text.muted"], "#8E8E98");
    }

    #[test]
    fn install_is_idempotent() {
        let dir = std::env::temp_dir().join(format!("veloce-capcut-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let first = install_theme(Some(&dir)).expect("instala").expect("há caminho");
        assert_eq!(first, dir.join("library").join("veloce.capcut.json"));
        let second = install_theme(Some(&dir)).expect("reinstala").expect("há caminho");
        assert_eq!(first, second);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn preview_quality_halves_each_axis() {
        assert_eq!(PreviewQuality::Half.scale(), 0.5);
        assert_eq!(PreviewQuality::Quarter.scale(), 0.25);
    }
}
