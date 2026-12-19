//! Página limpa do versículo do dia: leitura livre, pronta para screenshot/post.
//!
//! Não há `scroll_to_me` automático repetido; o usuário pode rolar e ler o
//! capítulo completo quando quiser. Nenhuma ação destrutiva.

use eframe::egui;

use crate::app::BibliaApp;
use crate::data::card::FormatoCard;
use crate::i18n::pt;
use crate::theme::{self, Palette};

pub fn ui(ui: &mut egui::Ui, app: &mut BibliaApp) {
    let p = theme::palette(app.tema_efetivo());
    ui.add_space(24.0);

    let (versiculo, nome_livro) = match app.versiculo_do_dia() {
        Ok(Some(v)) => v,
        Ok(None) => {
            ui.label(pt::NAO_HA_VERSICULO_DO_DIA_DISPONIVEL);
            return;
        }
        Err(erro) => {
            theme::aviso_erro(ui, &format!("Versículo do dia indisponível: {erro}"));
            return;
        }
    };

    let abreviacao = app
        .livros
        .iter()
        .find(|l| l.id == versiculo.livro_id)
        .map(|l| l.abreviacao.clone())
        .unwrap_or_else(|| nome_livro.clone());
    let referencia = crate::util::referencia(&abreviacao, versiculo.capitulo, versiculo.numero);

    // Coluna central calma; bom para captura de tela e compartilhamento.
    ui.horizontal(|ui| {
        ui.add_space(16.0);
        ui.vertical(|ui| {
            cabecalho(ui, "Versículo do dia", &p);
            ui.add_space(10.0);

            // Regra dourada única à esquerda (sem gradiente/cards).
            let inicio_y = ui.cursor().min.y;
            ui.indent("versiculo-dia", |ui| {
                ui.label(
                    egui::RichText::new(&versiculo.texto)
                        .font(theme::escritura_font(app.tamanho_fonte.px() + 4.0))
                        .color(p.ink),
                );
            });
            let fim_y = ui.cursor().min.y;
            let esquerda = ui.cursor().min.x;
            ui.painter().rect_filled(
                egui::Rect::from_min_size(
                    egui::pos2(esquerda - 10.0, inicio_y + 2.0),
                    egui::vec2(2.0, (fim_y - inicio_y - 4.0).max(0.0)),
                ),
                0.0,
                p.gold,
            );

            ui.add_space(10.0);
            ui.label(
                egui::RichText::new(format!("{} — {}", referencia, nome_livro))
                    .size(13.0)
                    .strong()
                    .color(p.gold),
            );

            ui.add_space(14.0);
            // #156: formato da imagem compartilhável (quadrado/story/paisagem).
            ui.horizontal_wrapped(|ui| {
                ui.label(
                    egui::RichText::new(pt::FORMATO_DA_IMAGEM)
                        .size(12.0)
                        .color(p.ink_soft),
                );
                egui::ComboBox::from_id_salt("versiculo-dia-formato")
                    .selected_text(app.ui.formato_card.rotulo())
                    .show_ui(ui, |ui| {
                        for formato in [
                            FormatoCard::Quadrado,
                            FormatoCard::Story,
                            FormatoCard::Paisagem,
                        ] {
                            ui.selectable_value(
                                &mut app.ui.formato_card,
                                formato,
                                formato.rotulo(),
                            );
                        }
                    });
            });

            ui.add_space(10.0);
            ui.horizontal_wrapped(|ui| {
                let min = egui::vec2(theme::ALVO_MINIMO, theme::ALVO_MINIMO);
                if theme::botao_primario(ui, "Ler capítulo completo", &p).clicked() {
                    app.ir_para(
                        versiculo.livro_id,
                        versiculo.capitulo,
                        Some(versiculo.numero),
                    );
                }
                if ui.add(egui::Button::new(pt::COPIAR_PARA_POST).min_size(min)).clicked() {
                    app.copiar(versiculo.id);
                }
                if ui
                    .add(egui::Button::new(pt::COMPARTILHAR_COMO_IMAGEM).min_size(min))
                    .clicked()
                {
                    app.exportar_versiculo_dia_imagem_formato(app.ui.formato_card);
                }
                let fav = app.favoritos_ids.contains(&versiculo.id);
                let rotulo = if fav { "Remover favorito" } else { "Favoritar" };
                if ui.add(egui::Button::new(rotulo).min_size(min)).clicked() {
                    app.toggle_favorito(versiculo.id);
                }
            });

            ui.add_space(10.0);
            ui.label(
                egui::RichText::new(
                    "Página pronta para captura de tela. Você pode rolar livremente; não há rolagem automática.",
                )
                .size(12.0)
                .color(p.ink_soft),
            );
        });
    });

    ui.add_space(24.0);
}

fn cabecalho(ui: &mut egui::Ui, titulo: &str, p: &Palette) {
    ui.label(
        egui::RichText::new(titulo)
            .size(12.0)
            .strong()
            .color(p.ink_soft),
    );
}
