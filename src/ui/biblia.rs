use eframe::egui;

use crate::app::BibliaApp;
use crate::data::models::Livro;
use crate::theme::{self, Palette};

pub fn ui(ui: &mut egui::Ui, app: &mut BibliaApp) {
    let p = theme::palette(app.tema_efetivo());

    let livro = app.livros.get(app.livro_idx);
    let nome = livro
        .map(|l| l.nome.clone())
        .unwrap_or_else(|| "Bíblia".into());
    let total = livro.map(|l| l.capitulos_total).unwrap_or(1).max(1);
    let capitulo = app.capitulo;
    let anterior = vizinho(&app.livros, app.livro_idx, capitulo, false);
    let seguinte = vizinho(&app.livros, app.livro_idx, capitulo, true);
    let pode_voltar = anterior.is_some();
    let pode_avancar = seguinte.is_some();

    // Barra de referência única. Rótulos textuais: os glifos de seta não são
    // cobertos pela fonte embutida e apareceriam como "?" em alguns sistemas.
    ui.horizontal(|ui| {
        let botao_voltar = egui::Button::new(egui::RichText::new("Anterior").size(12.0))
            .min_size(egui::vec2(theme::ALVO_MINIMO, theme::ALVO_MINIMO));
        if ui.add_enabled(pode_voltar, botao_voltar).clicked() {
            if let Some((id, _, cap)) = anterior.clone() {
                app.ir_para(id, cap, None);
            }
        }
        ui.add_space(6.0);
        if ui
            .button(egui::RichText::new(&nome).strong().color(p.ink))
            .clicked()
        {
            app.seletor_livros = true;
            app.set_status("Escolha um livro e um capítulo.");
        }
        ui.label(
            egui::RichText::new(format!("{} / {}", capitulo, total))
                .size(12.0)
                .color(p.ink_soft),
        );
        let botao_avancar = egui::Button::new(egui::RichText::new("Próximo").size(12.0))
            .min_size(egui::vec2(theme::ALVO_MINIMO, theme::ALVO_MINIMO));
        if ui.add_enabled(pode_avancar, botao_avancar).clicked() {
            if let Some((id, _, cap)) = seguinte.clone() {
                app.ir_para(id, cap, None);
            }
        }
        ui.add_space(10.0);
        if ui.button("Escolher livro").clicked() {
            app.seletor_livros = true;
            app.set_status("Escolha um livro e um capítulo.");
        }
    });
    ui.add_space(8.0);
    ui.separator();
    ui.add_space(20.0);

    let versiculos = app.versiculos.clone();
    let tamanho = app.tamanho_fonte.px() + 2.0;
    let numero_fonte = egui::FontId::new(12.0, egui::FontFamily::Name(theme::ESCRITURA.into()));
    let texto_fonte = egui::FontId::new(tamanho, egui::FontFamily::Name(theme::ESCRITURA.into()));

    // Coluna de leitura centralizada, com medida controlada.
    let largura_total = ui.available_width().min(ui.ctx().screen_rect().width());
    let largura = largura_total.min(660.0);
    let recuo = ((largura_total - largura) / 2.0).max(0.0);
    ui.horizontal(|ui| {
        ui.add_space(recuo);
        ui.allocate_ui_with_layout(
            egui::vec2(largura, 0.0),
            egui::Layout::top_down(egui::Align::LEFT),
            |ui| {
                ui.label(
                    egui::RichText::new(format!("{} {}", nome, capitulo))
                        .font(egui::FontId::new(
                            26.0,
                            egui::FontFamily::Name(theme::ESCRITURA.into()),
                        ))
                        .color(p.ink),
                );
                ui.label(
                    egui::RichText::new(format!("{} versículos", versiculos.len()))
                        .size(12.0)
                        .color(p.ink_soft),
                );
                ui.add_space(24.0);

                for v in &versiculos {
                    let favorito = app.favoritos_ids.contains(&v.id);
                    let selecionado = app.versiculo_sel == Some(v.numero);
                    ui.horizontal(|ui| {
                        let (marca, _) =
                            ui.allocate_exact_size(egui::vec2(2.0, 20.0), egui::Sense::hover());
                        if selecionado {
                            ui.painter().rect_filled(marca, 0.0, p.gold);
                        }
                        if app.mostrar_numeros {
                            ui.add_sized(
                                [32.0, 20.0],
                                egui::Label::new(
                                    egui::RichText::new(v.numero.to_string())
                                        .font(numero_fonte.clone())
                                        .strong()
                                        .color(p.gold),
                                ),
                            );
                        } else {
                            ui.add_space(32.0);
                        }
                        ui.vertical(|ui| {
                            ui.label(
                                egui::RichText::new(&v.texto)
                                    .font(texto_fonte.clone())
                                    .color(p.ink),
                            );
                            ui.add_space(4.0);

                            // No modo foco as ações se recolhem junto com a
                            // sidebar: sobra apenas o texto e a navegação.
                            if !app.modo_foco {
                                ui.horizontal(|ui| {
                                    let (rotulo, dica, cor) = if favorito {
                                        (
                                            "Remover favorito",
                                            "Remover este versículo dos favoritos",
                                            p.wine,
                                        )
                                    } else {
                                        (
                                            "Favoritar",
                                            "Guardar este versículo entre os favoritos",
                                            p.ink_soft,
                                        )
                                    };
                                    if theme::botao_acao(ui, rotulo, dica, cor, &p).clicked() {
                                        app.toggle_favorito(v.id);
                                    }
                                    if theme::botao_acao(
                                        ui,
                                        "Copiar",
                                        "Copiar o texto deste versículo",
                                        p.ink_soft,
                                        &p,
                                    )
                                    .clicked()
                                    {
                                        app.copiar(v.id);
                                    }
                                    if theme::botao_acao(
                                        ui,
                                        "Anotar",
                                        "Escrever uma anotação sobre este versículo",
                                        p.ink_soft,
                                        &p,
                                    )
                                    .clicked()
                                    {
                                        app.editar_anotacao(v.id, None);
                                    }
                                    // Referências cruzadas (#57): painel por versículo.
                                    let refs_aberta =
                                        app.referencias_cruzadas_versiculo == Some(v.id);
                                    let (rotulo_refs, dica_refs, cor_refs) = if refs_aberta {
                                        (
                                            "Referências ✓",
                                            "Fechar referências cruzadas deste versículo",
                                            p.gold,
                                        )
                                    } else {
                                        (
                                            "Referências",
                                            "Ver versículos relacionados a este versículo",
                                            p.ink_soft,
                                        )
                                    };
                                    if theme::botao_acao(ui, rotulo_refs, dica_refs, cor_refs, &p)
                                        .clicked()
                                    {
                                        app.toggle_referencias_cruzadas(v.id);
                                    }
                                });
                            }
                            if app.referencias_cruzadas_versiculo == Some(v.id) {
                                ui.add_space(8.0);
                                crate::ui::referencias::painel(ui, app, v.id, &p);
                            }
                        });
                    });
                    ui.add_space(14.0);
                }

                ui.add_space(22.0);
                ui.separator();
                ui.add_space(10.0);
                navegacao_inferior(ui, app, &p, anterior, seguinte);
            },
        );
    });
    ui.add_space(24.0);
}

/// Próximo capítulo (ou primeiro capítulo do livro seguinte), se existir.
fn vizinho(
    livros: &[Livro],
    indice: usize,
    capitulo: i32,
    avancar: bool,
) -> Option<(i64, String, i32)> {
    if avancar {
        if let Some(l) = livros.get(indice) {
            if capitulo < l.capitulos_total {
                return Some((l.id, l.abreviacao.clone(), capitulo + 1));
            }
        }
        livros
            .get(indice + 1)
            .map(|l| (l.id, l.abreviacao.clone(), 1))
    } else {
        if capitulo > 1 {
            return livros
                .get(indice)
                .map(|l| (l.id, l.abreviacao.clone(), capitulo - 1));
        }
        if indice == 0 {
            None
        } else {
            livros
                .get(indice - 1)
                .map(|l| (l.id, l.abreviacao.clone(), l.capitulos_total))
        }
    }
}

fn navegacao_inferior(
    ui: &mut egui::Ui,
    app: &mut BibliaApp,
    p: &Palette,
    anterior: Option<(i64, String, i32)>,
    seguinte: Option<(i64, String, i32)>,
) {
    let tem_anterior = anterior.is_some();
    let tem_seguinte = seguinte.is_some();
    let rotulo_anterior = anterior
        .as_ref()
        .map(|(_, a, c)| format!("Anterior: {} {}", a, c))
        .unwrap_or_else(|| "Início".to_string());
    let rotulo_seguinte = seguinte
        .as_ref()
        .map(|(_, a, c)| format!("Próximo: {} {}", a, c))
        .unwrap_or_else(|| "Fim".to_string());

    let alvo = egui::vec2(theme::ALVO_MINIMO, theme::ALVO_MINIMO);
    ui.columns(2, |colunas| {
        let (esquerda, direita) = colunas.split_at_mut(1);
        if esquerda[0]
            .add_enabled(
                tem_anterior,
                egui::Button::new(
                    egui::RichText::new(rotulo_anterior)
                        .size(12.0)
                        .color(p.ink_soft),
                )
                .min_size(alvo),
            )
            .clicked()
        {
            if let Some((id, _, cap)) = anterior {
                app.ir_para(id, cap, None);
            }
        }
        direita[0].with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if ui
                .add_enabled(
                    tem_seguinte,
                    egui::Button::new(
                        egui::RichText::new(rotulo_seguinte)
                            .size(12.0)
                            .color(p.ink_soft),
                    )
                    .min_size(alvo),
                )
                .clicked()
            {
                if let Some((id, _, cap)) = seguinte {
                    app.ir_para(id, cap, None);
                }
            }
        });
    });
}
