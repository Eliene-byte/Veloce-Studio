//! Micro-interações e animações suaves do Veloce Studio (modo CapCut), leves em CPU/RAM:
//! interpolação exponencial nativa (sem springs caros) e pulsos temporizados que pedem repaint
//! apenas enquanto vivos. Tudo em 60 fps: as animações são avaliadas junto do frame do egui.

use egui::{Color32, Context, Id};

/// O fator de suavização exponencial para um passo de `dt` s com velocidade `speed` (1/s):
/// quanto maior `speed`, mais rápido o valor segue o alvo. Matemática pura, sem estado.
pub fn smooth_factor(dt: f32, speed: f32) -> f32 {
    1.0 - (-(dt.max(0.0) * speed.max(0.0))).exp()
}

/// Desliza `prev` em direção a `target` com suavização exponencial (60 fps, custo de uma conta).
pub fn glide(prev: f64, target: f64, dt: f32, speed: f32) -> f64 {
    prev + (target - prev) * f64::from(smooth_factor(dt, speed))
}

/// O playhead suavizado do monitor: o valor mostrado desliza até o alvo (reprodução, saltos,
/// buscas) em ~1/22 s, e acompanha na hora quando o usuário arrasta a agulha (`grabbed`),
/// pois a manipulação direta nunca deve ter atraso. O estado vive na memória temporária do
/// egui, sem tocar no esquema de sessão.
pub fn glide_playhead(ctx: &Context, key: impl std::hash::Hash + std::fmt::Debug, target: f64, grabbed: bool) -> f64 {
    let id = Id::new(("veloce.anim.playhead", key));
    let dt = ctx.input(|i| i.stable_dt);
    let prev = ctx.data_mut(|d| d.get_temp::<f64>(id)).unwrap_or(target);
    let next = if grabbed { target } else { glide(prev, target, dt, 22.0) };
    ctx.data_mut(|d| d.insert_temp(id, next));
    // Sempre animar até o valor assentar: repaint com prazo, sem laço livre.
    if (next - target).abs() > f64::EPSILON {
        ctx.request_repaint_after(std::time::Duration::from_millis(16));
    }
    next
}

/// Um pulso que decai de 1.0 a 0 em `seconds` a cada vez que `fire` muda para `true`
/// (transição de borda). Enquanto o pulso vive, o frame pede repaint (16 ms); depois, silêncio.
pub fn pulse(ctx: &Context, key: impl std::hash::Hash + std::fmt::Debug, fire: bool, seconds: f32) -> f32 {
    let id = Id::new(("veloce.anim.pulse", key));
    #[derive(Clone, Copy)]
    struct Pulse {
        started: f64,
        armed: bool,
    }
    let now = ctx.input(|i| i.time);
    let mut state = ctx.data_mut(|d| d.get_temp::<Pulse>(id)).unwrap_or(Pulse { started: f64::NEG_INFINITY, armed: fire });
    if fire && !state.armed {
        state = Pulse { started: now, armed: true };
    }
    state.armed = fire;
    ctx.data_mut(|d| d.insert_temp(id, state));
    let age = (now - state.started) as f32;
    if fire && age >= 0.0 && age < seconds {
        ctx.request_repaint_after(std::time::Duration::from_millis(16));
        return (1.0 - age / seconds).max(0.0);
    }
    0.0
}

/// A barra ciano de aba ativa que desliza (CapCut): devolve a posição x (em pt) da barra de
/// 2 px sob a aba ativa, deslizando suavemente de onde estava. `tabs` são as posições centrais
/// das abas, em ordem; `active` é o índice da aba ativa.
pub fn sliding_tab_x(ctx: &Context, key: impl std::hash::Hash + std::fmt::Debug, tabs: &[f32], active: usize) -> f32 {
    let Some(&target) = tabs.get(active) else { return 0.0 };
    let id = Id::new(("veloce.anim.tabBar", key));
    let dt = ctx.input(|i| i.stable_dt);
    let prev = ctx.data_mut(|d| d.get_temp::<f32>(id)).unwrap_or(target);
    let next = glide(f64::from(prev), f64::from(target), dt, 18.0) as f32;
    ctx.data_mut(|d| d.insert_temp(id, next));
    if (next - target).abs() > f32::EPSILON {
        ctx.request_repaint_after(std::time::Duration::from_millis(16));
    }
    next
}

/// A barra ciano (#00E5FF, 2 px) sob a aba ativa, deslizando. Pinte na camada do strip.
pub fn paint_sliding_bar(painter: &egui::Painter, x_center: f32, y_top: f32, width: f32, color: Color32) {
    let rect = egui::Rect::from_min_max(
        egui::pos2(x_center - width / 2.0, y_top),
        egui::pos2(x_center + width / 2.0, y_top + 2.0),
    );
    painter.rect_filled(rect, 1.0, color);
}

/// Uma gaveta expansível que abre e fecha deslizando: a altura mostrada interpola de 0 ao
/// tamanho natural (ou de volta), com recorte do conteúdo durante a transição. `open` é o
/// estado pedido; devolve o quanto abrir (0.0..=1.0) para o chamador pintar o conteúdo.
pub fn drawer_open(ctx: &Context, key: impl std::hash::Hash + std::fmt::Debug, open: bool, natural_height: f32) -> f32 {
    let id = Id::new(("veloce.anim.drawer", key));
    let dt = ctx.input(|i| i.stable_dt);
    let prev = ctx.data_mut(|d| d.get_temp::<f32>(id)).unwrap_or(if open { 1.0 } else { 0.0 });
    let target = if open { 1.0 } else { 0.0 };
    let next = glide(f64::from(prev), f64::from(target), dt, 14.0) as f32;
    let next = if (next - target).abs() < 0.002 { target } else { next };
    ctx.data_mut(|d| d.insert_temp(id, next));
    if next != target && natural_height > 0.0 {
        ctx.request_repaint_after(std::time::Duration::from_millis(16));
    }
    next
}
