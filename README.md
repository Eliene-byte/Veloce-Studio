# Veloce Studio

**Veloce Studio** (`veloce-studio`) é um editor de vídeo não-linear independente, escuro,
minimalista e ultrarrápido — arquitetura em Rust/wgpu, timeline multitrack, curvas Bézier,
coloração estilo DaVinci (rodas de cor, LUTs `.cube`, escopos) e compatibilidade total com GPUs
Windows legadas (tier DirectX 11 — Intel HD 4400 / NVIDIA 820M) e máquinas com 8 GB de RAM.

Projeto do Veloce Studio (`.veloce`, antes `.fcproj` na base FilmCraft).

## Identidade visual

| Papel | Valor |
|---|---|
| Fundo base | `#121214` |
| Painéis e cartões (raio 8 px) | `#1B1B1F` |
| Superfície elevada / hover | `#25252B` |
| Bordas e divisórias (1 px) | `#2A2A32` |
| Destaque ativo (Exportar, abas, playhead) | `#00E5FF` (sobre `#0A0A0C`) |
| Texto principal / secundário | `#F2F2F5` / `#8E8E98` |
| Canvas do player | `#0D0D0F` |

A paleta exata é o tema **“Veloce CapCut”** (`assets/themes/veloce-capcut.json`), instalado
automaticamente na biblioteca do theme store na primeira abertura e fixado como padrão
(`crates/ui-egui/src/capcut.rs`, `crates/ui-egui/src/appearance.rs`).

## Recursos por fase

1. **Rebranding completo** — executável `veloce-studio`, extensão `.veloce` (leitura de
   `.fcproj` mantida pelo mesmo formato), caminhos `%APPDATA%\Veloce Studio`, diálogos, títulos,
   logo vetorial (`assets/icons/veloce-logo.svg`) e ícone nativo (`.ico`/`.png` gerados da mesma
   arte por `tools/gen_icons.py`).
2. **Estabilidade e DirectX 11** — escada de gráficos com fallback automático: `DX12 | VULKAN`
   primeiro; em falha, o tier legado abre também o backend OpenGL do wgpu (o caminho suportado
   para hardware da geração DirectX 11) com seleção do primeiro adaptador físico utilizável,
   registrado nos logs (`apps/veloce-studio/src/main.rs`, `apply_graphics`). Sem GPU utilizável o
   compositor de CPU renderiza os mesmos quadros. Cache de quadros em RAM com teto automático de
   **1.5 GB** (`MemoryPrefs::frame_cache_mb`) e seletor de qualidade de pré-visualização
   **1/1 · 1/2 · 1/4** (`capcut::PreviewQuality`) para 60 FPS na timeline.
3. **Layout CapCut de 4 zonas** — barra superior 38 px, gaveta de recursos, player central,
   inspetor híbrido (modo fácil + Curvas Pro Bézier + Rodas de Cor/LUTs) e timeline magnética
   (Modo Ímã ON/OFF) com playhead arrastável, waveform e trilhas de sobreposição.
4. **Presets 1-Clique (`.velocepreset`)** — leitor/exportador JSON com validação segura contra
   valores não-finitos (NaN/Infinity) e **10 presets embutidos** em `assets/presets/` e no
   binário (`veloce_engine::presets::builtin_presets`), aplicáveis com um clique/duplo-clique no
   bin de Presets do painel de Efeitos.

## Compilação (Windows)

Requisitos: Rust 1.95+ (`rustup update`), Windows 10+ (recomendado) para DX12; Windows 8.1/GPUs
antigas usam o tier legado automaticamente.

```powershell
git clone https://github.com/Eliene-byte/Veloce-Studio.git
cd Veloce-Studio
cargo check
cargo clippy --workspace --all-targets
cargo build --release
.\target\release\veloce-studio.exe
```

Verificações:

```powershell
cargo test --workspace          # testes unitários e de integração
cargo run -p veloce-cli -- --help
```

Atalhos úteis: `--graphics default|dx12|software` escolhe o modo de gráficos; `WGPU_BACKEND`
restringe os backends; `--data-dir <pasta>` redireciona configuração/cache.

## Árvore resumida

```
apps/veloce-studio/        # aplicativo (binário veloce-studio): startup, gráficos, ícones
apps/veloce-cli/           # CLI de controle/automação
apps/veloce-web/           # build web
crates/veloce-core? …      # motor em camadas:
crates/project             #   modelo de projeto, efeitos (EffectDef/EffectInstance), presets
crates/engine              #   comandos, autosave, presets .velocepreset (validação NaN/Inf)
crates/gpu                 #   compositor wgpu (composite/fx/lut/mask/transition.wgsl) + adapter
crates/render              #   composição de quadros (CPU/GPU)
crates/ui-egui             #   interface (tema Veloce CapCut, painéis, timeline, inspetor)
assets/icons/              #   veloce-logo.svg + 32 ícones SVG (18 px, traço 1.5 px)
assets/themes/             #   veloce-capcut.json (paleta exata)
assets/presets/            #   10 presets .velocepreset embutidos
tools/                     # geradores (fonte 5x7, ícones, rebrand)
```

## Licença

MIT OR Apache-2.0 (derivado do base FilmCraft, `storytold/filmcraft`).
