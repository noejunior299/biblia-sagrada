//! Painel por versículo de **referências cruzadas** (#57).
//!
//! Lista os versículos relacionados ao versículo aberto, ordenados por
//! relevância, com navegação direta (`BibliaApp::abrir_versiculo`).

use eframe::egui;

use crate::app::BibliaApp;
use crate::i18n::pt;
use crate::theme::{self, Palette};
use crate::util;

/// Renderiza o painel de referências cruzadas do versículo `versiculo_id`.
/// Chamado só quando `app.referencias_cruzadas_versiculo == Some(versiculo_id)`.
pub fn painel(ui: &mut egui::Ui, app: &mut BibliaApp, versiculo_id: i64, p: &Palette) {
    let referencias = app.referencias_cruzadas.clone();
    let fonte_ref = egui::FontId::new(12.0, egui::FontFamily::Name(theme::ESCRITURA.into()));

    egui::Frame::NONE
        .fill(p.surface)
        .corner_radius(8.0)
        .inner_margin(egui::Margin::same(12))
        .stroke(egui::Stroke::new(1.0_f32, p.rule))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                ui.label(
                    egui::RichText::new(pt::REFERENCIAS_CRUZADAS)
                        .size(13.0)
                        .strong()
                        .color(p.ink),
                );
                ui.label(
                    egui::RichText::new(format!("{}", referencias.len()))
                        .size(12.0)
                        .color(p.ink_soft),
                );
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if theme::botao_acao(ui, "Fechar", "Fechar o painel", p.ink_soft, p).clicked() {
                        app.toggle_referencias_cruzadas(versiculo_id);
                    }
                });
            });
            ui.add_space(8.0);

            if referencias.is_empty() {
                ui.label(
                    egui::RichText::new(pt::NENHUMA_REFERENCIA_CRUZADA_PARA_ESTE_VERSICULO)
                        .size(12.0)
                        .color(p.ink_soft),
                );
                return;
            }

            for r in &referencias {
                let rotulo_ref = util::referencia(&r.abreviacao, r.capitulo, r.versiculo_numero);
                ui.horizontal(|ui| {
                    // Navegar: abre o versículo alvo na página Bíblia.
                    let botao = egui::Button::new(
                        egui::RichText::new(&rotulo_ref)
                            .font(fonte_ref.clone())
                            .strong()
                            .color(p.gold),
                    )
                    .frame(false)
                    .min_size(egui::vec2(theme::ALVO_MINIMO, theme::ALVO_MINIMO));
                    let resposta = ui
                        .add(botao)
                        .on_hover_text(format!("Abrir {} — {}", rotulo_ref, r.livro_nome));
                    theme::foco_visivel(ui, &resposta, p);
                    if resposta.clicked() {
                        app.abrir_versiculo(r.referencia_versiculo_id);
                    }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if theme::botao_acao(
                            ui,
                            "Abrir",
                            &format!("Ir para {rotulo_ref}"),
                            p.ink_soft,
                            p,
                        )
                        .clicked()
                        {
                            app.abrir_versiculo(r.referencia_versiculo_id);
                        }
                    });
                });
                ui.label(
                    egui::RichText::new(util::truncar(&r.texto, 140))
                        .size(12.0)
                        .color(p.ink_soft),
                );
                ui.add_space(8.0);
            }
        });
}
