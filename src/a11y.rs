//! Acessibilidade (WCAG 2.2) sobre o egui 0.31 + AccessKit (issue #61).
//!
//! egui 0.31 já emite uma árvore AccessKit quando a feature `accesskit` está
//! ativa (eframe liga). Este módulo adiciona:
//! - **rótulos acessíveis** explícitos via `Response::widget_info`
//!   (`egui::WidgetInfo`) — `widget_info`;
//! - **`announce` / live region** para status e erros (`accesskit::Live`);
//! - **contraste WCAG AA** testável (`contrast_ratio`, testes no `theme`).
//!
//! Contrato WCAG relevante:
//! - 1.4.3 Contrast (Minimum, AA): texto normal ≥ 4.5:1; texto grande ≥ 3:1.
//! - 1.4.11 Non-text Contrast (AA): UI/borda ≥ 3:1.
//! - 1.4.4 Resize Text: escala global ≥ 200% (`ctx.set_zoom_factor`, #61).
//! - 2.1.1 Keyboard: tudo operável por teclado; `ALVO_MINIMO` ≥ 44 (2.5.5/2.5.8).
//! - 2.3.3 Animation from Interactions: `reduce_motion` zera `animation_time`.
//! - 4.1.2 Name, Role, Value; 4.1.3 Status Messages: `announce` live region.

use eframe::egui;

/// Id estável do nó AccessKit da região `aria-live` (status/erros).
pub const LIVE_REGION_ID: &str = "biblia-live-region";

/// Anuncia uma mensagem para tecnologia assistiva (WCAG 4.1.3 Status Messages).
///
/// Marca um nó AccessKit `Role::Status` com `Live::Polite`. Em conjunto com a
/// renderização visível (`ui::overlays::status`), o leitor de tela anuncia sem
/// roubar foco. `Live::Assertive` reservado para erros críticos.
pub fn announce(ctx: &egui::Context, message: &str) {
    announce_com_nivel(ctx, message, egui::accesskit::Live::Polite);
}

/// `announce` com nível de urgência explícito.
pub fn announce_com_nivel(ctx: &egui::Context, message: &str, nivel: egui::accesskit::Live) {
    let message = message.trim();
    if message.is_empty() {
        return;
    }
    let id = egui::Id::new(LIVE_REGION_ID);
    // `accesskit_node_builder` é no-op quando AccessKit está inativo.
    ctx.accesskit_node_builder(id, |node| {
        node.set_role(egui::accesskit::Role::Status);
        node.set_live(nivel);
        node.set_label(message.to_owned());
        node.set_value(message.to_owned());
    });
    // Força um frame para o nó ser reavaliado/publicado.
    ctx.request_repaint();
}

/// Rótulo acessível + tipo (`widget_info`, WCAG 4.1.2) num `Response`.
pub fn widget_info(
    resposta: &egui::Response,
    tipo: egui::WidgetType,
    rotulo: impl Into<String>,
    ativo: bool,
) {
    let rotulo = rotulo.into();
    resposta.widget_info(|| egui::WidgetInfo::labeled(tipo, true, rotulo.clone()));
    let _ = ativo; // `ativo` reservado para estados custom; `enabled` já vem do egui.
}

/// `widget_info` para item selecionável (versículo, aba, favorito).
pub fn selecionavel(resposta: &egui::Response, rotulo: impl Into<String>, selecionado: bool) {
    let rotulo = rotulo.into();
    resposta.widget_info(|| {
        egui::WidgetInfo::selected(
            egui::WidgetType::SelectableLabel,
            true,
            selecionado,
            rotulo.clone(),
        )
    });
}

/// Contraste WCAG entre duas cores (1.0 = idêntico; ≥4.5 AA texto; ≥3 AA não-texto).
///
/// #140: usado pelos testes de contraste do `theme`; o cálculo ignora alfa —
/// compor antes com [`compor_sobre`] quando a cor for translúcida (Vidro).
#[cfg(test)]
pub fn contrast_ratio(a: egui::Color32, b: egui::Color32) -> f32 {
    let la = luminance(a);
    let lb = luminance(b);
    let (hi, lo) = if la >= lb { (la, lb) } else { (lb, la) };
    (hi + 0.05) / (lo + 0.05)
}

/// Compõe `frente` (possivelmente translúcida) sobre `fundo` opaco (#140).
///
/// É assim que o olho vê superfícies translúcidas (tema Vidro): o contraste
/// real é o da cor composta, não o do RGBA cru.
#[cfg(test)]
pub fn compor_sobre(frente: egui::Color32, fundo: egui::Color32) -> egui::Color32 {
    // `Color32` guarda RGB **pré-multiplicado** pelo alfa; desmultiplicar
    // antes de compor, senão o alfa incide duas vezes (o `rule` do Vidro
    // parecia bem mais escuro do que o olho vê).
    let [fr, fg, fb, fa] = frente.to_srgba_unmultiplied();
    let [br, bg, bb, _] = fundo.to_srgba_unmultiplied();
    let alfa = fa as f32 / 255.0;
    let canal = |f: u8, b: u8| -> u8 {
        (f as f32 * alfa + b as f32 * (1.0 - alfa))
            .round()
            .clamp(0.0, 255.0) as u8
    };
    egui::Color32::from_rgb(canal(fr, br), canal(fg, bg), canal(fb, bb))
}

/// Luminância relativa WCAG (sRGB → linear).
#[cfg(test)]
fn luminance(c: egui::Color32) -> f32 {
    fn canal(v: u8) -> f32 {
        let s = v as f32 / 255.0;
        if s <= 0.03928 {
            s / 12.92
        } else {
            ((s + 0.055) / 1.055).powf(2.4)
        }
    }
    let r = canal(c.r());
    let g = canal(c.g());
    let b = canal(c.b());
    0.2126 * r + 0.7152 * g + 0.0722 * b
}

/// Limite WCAG AA para texto normal.
#[cfg(test)]
pub const CONTRASTE_AA_TEXTO: f32 = 4.5;
/// Limite WCAG AA para contraste de não-texto (1.4.11).
#[cfg(test)]
pub const CONTRASTE_AA_NAO_TEXTO: f32 = 3.0;
/// Limite WCAG AAA para texto normal (alto contraste).
#[cfg(test)]
pub const CONTRASTE_AAA_TEXTO: f32 = 7.0;

#[cfg(test)]
mod testes {
    use super::*;

    /// Checklist a11y do CI (WCAG 2.2): limites do design system.
    #[test]
    fn checklist_a11y_wcag_22() {
        const { assert!(CONTRASTE_AA_TEXTO >= 4.5) };
        const { assert!(CONTRASTE_AA_NAO_TEXTO >= 3.0) };
        const { assert!(CONTRASTE_AAA_TEXTO >= 7.0) };
        const { assert!(crate::theme::ALVO_MINIMO >= 44.0) };
        assert_eq!(LIVE_REGION_ID, "biblia-live-region");
    }
}
