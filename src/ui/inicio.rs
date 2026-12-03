//! Tela inicial (#33/#30/#32).
//!
//! #56: lê os caches do app por referência (sem consulta SQLite nem `.clone()`
//! por frame) e aplica ações do usuário *após* renderizar, evitando conflitos
//! de borrow sem clonar dados.

use chrono::{Local, Timelike};
use eframe::egui;

use crate::app::{BibliaApp, Pagina};
use crate::theme::{self, Palette};

/// Ação adiada coletada durante a renderização (#56).
enum InicioAcao {
    IrPara(i64, i32),
    AbrirVersiculo(i64),
    Navegar(Pagina),
    EditarAnotacao(i64, Option<i64>),
    NovaAnotacaoInicio,
}

pub fn ui(ui: &mut egui::Ui, app: &mut BibliaApp) {
    let p = theme::palette(app.tema_efetivo());
    let mut acao: Option<InicioAcao> = None;

    ui.add_space(28.0);
    ui.label(
        egui::RichText::new(saudacao())
            .size(26.0)
            .strong()
            .color(p.ink),
    );
    ui.label(
        egui::RichText::new("Que a palavra de Deus ilumine o seu dia.")
            .size(14.0)
            .color(p.ink_soft),
    );
    ui.add_space(26.0);

    versiculo_do_dia(ui, app, &p, &mut acao);

    // #56: caches do app por referência — sem consulta SQLite por frame.
    let historico = &app.historico;
    let versiculos_visitados = &app.historico_versiculos;
    let favoritos = &app.favoritos;
    let anotacoes = &app.anotacoes;

    ui.add_space(30.0);
    titulo(ui, "Continue de onde parou", &p);
    match historico.first() {
        Some(h) => {
            ui.label(
                egui::RichText::new(format!("{} {}", h.livro_nome, h.capitulo))
                    .font(escritura(app, 20.0))
                    .color(p.ink),
            );
            ui.label(
                egui::RichText::new(crate::util::data_relativa(&h.acessado_em))
                    .size(12.0)
                    .color(p.ink_soft),
            );
            ui.add_space(6.0);
            let (livro_id, capitulo) = (h.livro_id, h.capitulo);
            if ui.button("Continuar leitura").clicked() {
                acao = Some(InicioAcao::IrPara(livro_id, capitulo));
            }
        }
        None => match versiculos_visitados.first() {
            // Sem capítulos no histórico, o último versículo visitado é o
            // ponto mais próximo de onde a leitura parou.
            Some(v) => {
                ui.label(
                    egui::RichText::new(crate::util::referencia(
                        &v.abreviacao,
                        v.capitulo,
                        v.numero,
                    ))
                    .font(escritura(app, 20.0))
                    .color(p.ink),
                );
                ui.label(
                    egui::RichText::new(crate::util::data_relativa(&v.acessado_em))
                        .size(12.0)
                        .color(p.ink_soft),
                );
                ui.add_space(6.0);
                let versiculo_id = v.versiculo_id;
                if ui.button("Continuar leitura").clicked() {
                    acao = Some(InicioAcao::AbrirVersiculo(versiculo_id));
                }
            }
            None => {
                ui.label(
                    egui::RichText::new(
                        "Sua leitura aparece aqui assim que você abrir um capítulo.",
                    )
                    .size(13.0)
                    .color(p.ink_soft),
                );
                ui.add_space(6.0);
                if ui.button("Abrir a Bíblia").clicked() {
                    acao = Some(InicioAcao::Navegar(Pagina::Biblia));
                }
            }
        },
    }

    ui.add_space(28.0);
    titulo(ui, "Leitura recente", &p);
    let capitulos_recentes = historico.iter().skip(1).take(4);
    let usar_versiculos = historico.iter().skip(1).take(4).next().is_none();
    if !usar_versiculos {
        for h in capitulos_recentes {
            let rotulo = format!(
                "{} {}   {}",
                h.abreviacao,
                h.capitulo,
                crate::util::data_relativa(&h.acessado_em)
            );
            let (livro_id, capitulo) = (h.livro_id, h.capitulo);
            if ui.button(rotulo).clicked() {
                acao = Some(InicioAcao::IrPara(livro_id, capitulo));
            }
        }
    } else if !versiculos_visitados.is_empty() {
        // Fallback (#30): um único capítulo no histórico não é "nenhuma
        // leitura". Os versículos visitados preenchem a lista.
        for h in versiculos_visitados.iter().take(4) {
            let rotulo = format!(
                "{}   {}",
                crate::util::referencia(&h.abreviacao, h.capitulo, h.numero),
                crate::util::data_relativa(&h.acessado_em)
            );
            let versiculo_id = h.versiculo_id;
            if ui.button(rotulo).clicked() {
                acao = Some(InicioAcao::AbrirVersiculo(versiculo_id));
            }
        }
    } else {
        // Uma única orientação: nunca duas mensagens vazias na mesma tela.
        ui.label(
            egui::RichText::new(
                "Nenhuma leitura recente ainda. Abra um capítulo ou um versículo para começar.",
            )
            .size(13.0)
            .color(p.ink_soft),
        );
    }

    // Quando os versículos já serviram de fallback, a seção abaixo seria
    // duplicada — por isso ela só aparece se houver capítulos recentes.
    if !usar_versiculos {
        ui.add_space(28.0);
        titulo(ui, "Versículos visitados", &p);
        if versiculos_visitados.is_empty() {
            ui.label(
                egui::RichText::new(
                    "Abra um versículo pela busca ou pela leitura para guardá-lo aqui.",
                )
                .size(13.0)
                .color(p.ink_soft),
            );
        } else {
            for h in versiculos_visitados.iter().take(5) {
                let referencia = crate::util::referencia(&h.abreviacao, h.capitulo, h.numero);
                let quando = crate::util::data_relativa(&h.acessado_em);
                let id = h.versiculo_id;
                let trecho = crate::util::truncar(&h.texto, 88);

                ui.horizontal(|ui| {
                    ui.label(
                        egui::RichText::new(referencia)
                            .size(12.0)
                            .strong()
                            .color(p.gold),
                    );
                    ui.label(egui::RichText::new(quando).size(12.0).color(p.ink_soft));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui
                            .button(egui::RichText::new("Abrir").color(p.ink))
                            .clicked()
                        {
                            acao = Some(InicioAcao::AbrirVersiculo(id));
                        }
                    });
                });
                ui.label(egui::RichText::new(trecho).size(13.0).color(p.ink_soft));
                ui.add_space(8.0);
            }
        }
    }

    // TODO(#30): uma página completa de histórico — capítulos e versículos,
    // busca, ordenação, remoção individual e limpeza com confirmação — fica
    // para depois se não couber nesta rodada de UI. A Início mostra apenas o
    // resumo acima, sem duplicar listas nem estados vazios.

    ui.add_space(28.0);
    titulo(ui, "Favoritos recentes", &p);
    if favoritos.is_empty() {
        ui.label(
            egui::RichText::new(
                "Nenhum favorito ainda. Use o botão Favoritar ao lado de um versículo.",
            )
            .size(13.0)
            .color(p.ink_soft),
        );
    } else {
        for f in favoritos.iter().take(3) {
            ui.horizontal(|ui| {
                ui.label(
                    egui::RichText::new(crate::util::referencia(
                        &f.abreviacao,
                        f.capitulo,
                        f.versiculo_numero,
                    ))
                    .size(12.0)
                    .strong()
                    .color(p.gold),
                );
                ui.label(
                    egui::RichText::new(crate::util::truncar(&f.texto, 64))
                        .size(12.0)
                        .color(p.ink_soft),
                );
                let versiculo_id = f.versiculo_id;
                if ui.button("Ler").clicked() {
                    acao = Some(InicioAcao::AbrirVersiculo(versiculo_id));
                }
            });
        }
    }

    ui.add_space(28.0);
    titulo(ui, "Anotações recentes", &p);
    if anotacoes.is_empty() {
        ui.label(
            egui::RichText::new(
                "Nenhuma anotação ainda. Escreva o que um versículo desperta em você.",
            )
            .size(13.0)
            .color(p.ink_soft),
        );
    } else {
        for a in anotacoes.iter().take(3) {
            ui.horizontal(|ui| {
                ui.label(
                    egui::RichText::new(&a.titulo)
                        .size(13.0)
                        .strong()
                        .color(p.ink),
                );
                ui.label(
                    egui::RichText::new(crate::util::referencia(
                        &a.abreviacao,
                        a.capitulo,
                        a.versiculo_numero,
                    ))
                    .size(12.0)
                    .color(p.gold),
                );
                let (versiculo_id, anotacao_id) = (a.versiculo_id, a.id);
                if ui.button("Abrir").clicked() {
                    acao = Some(InicioAcao::EditarAnotacao(versiculo_id, Some(anotacao_id)));
                }
            });
        }
    }

    ui.add_space(28.0);
    titulo(ui, "Ações rápidas", &p);
    ui.horizontal_wrapped(|ui| {
        if ui.button("Continuar leitura").clicked() {
            if let Some(h) = historico.first() {
                acao = Some(InicioAcao::IrPara(h.livro_id, h.capitulo));
            } else if let Some(v) = versiculos_visitados.first() {
                acao = Some(InicioAcao::AbrirVersiculo(v.versiculo_id));
            } else {
                acao = Some(InicioAcao::Navegar(Pagina::Biblia));
            }
        }
        if ui.button("Buscar versículo").clicked() {
            acao = Some(InicioAcao::Navegar(Pagina::Busca));
        }
        if ui.button("Ver favoritos").clicked() {
            acao = Some(InicioAcao::Navegar(Pagina::Favoritos));
        }
        if ui.button("Ver histórico").clicked() {
            acao = Some(InicioAcao::Navegar(Pagina::Historico));
        }
        if ui.button("Nova anotação").clicked() {
            acao = Some(InicioAcao::NovaAnotacaoInicio);
        }
    });
    ui.add_space(28.0);

    // #56: aplica ações após liberar os borrows dos caches.
    match acao {
        Some(InicioAcao::IrPara(livro_id, capitulo)) => app.ir_para(livro_id, capitulo, None),
        Some(InicioAcao::AbrirVersiculo(id)) => app.abrir_versiculo(id),
        Some(InicioAcao::Navegar(pagina)) => app.navegar(pagina),
        Some(InicioAcao::EditarAnotacao(versiculo_id, anotacao_id)) => {
            app.editar_anotacao(versiculo_id, anotacao_id)
        }
        Some(InicioAcao::NovaAnotacaoInicio) => match versiculo_para_anotacao(app) {
            Some(id) => app.editar_anotacao(id, None),
            None => {
                app.navegar(Pagina::Biblia);
                app.set_status("Abra um versículo na Bíblia para escrever uma anotação.");
            }
        },
        None => {}
    }
}

fn titulo(ui: &mut egui::Ui, texto: &str, p: &Palette) {
    ui.label(egui::RichText::new(texto).size(16.0).strong().color(p.ink));
    ui.add_space(8.0);
}

fn escritura(app: &BibliaApp, extra: f32) -> egui::FontId {
    egui::FontId::new(
        app.tamanho_fonte.px() + extra,
        egui::FontFamily::Name(theme::ESCRITURA.into()),
    )
}

/// Mesmo comportamento do botão da tela Anotações (#40): usa o versículo
/// atual ou o mais próximo disponível — visitado recentemente, favorito,
/// anotado e, por fim, o primeiro da Bíblia.
fn versiculo_para_anotacao(app: &BibliaApp) -> Option<i64> {
    if let Some(id) = app.versiculo_atual_id() {
        return Some(id);
    }
    // #56: histórico cacheado, sem consulta SQLite.
    if let Some(h) = app.historico_versiculos.first() {
        return Some(h.versiculo_id);
    }
    if let Some(f) = app.favoritos.first() {
        return Some(f.versiculo_id);
    }
    if let Some(a) = app.anotacoes.first() {
        return Some(a.versiculo_id);
    }
    let livro = app.livros.first()?;
    let versiculos = app.db.versiculos(livro.id, 1).ok()?;
    versiculos.first().map(|v| v.id)
}

fn versiculo_do_dia(
    ui: &mut egui::Ui,
    app: &mut BibliaApp,
    p: &Palette,
    acao: &mut Option<InicioAcao>,
) {
    // #56: `versiculo_dia` cacheado; no máximo uma consulta por dia.
    app.atualizar_versiculo_dia();
    let Some((versiculo, nome_livro)) = app.versiculo_dia() else {
        return;
    };
    // Lê por referência; aplica `abrir_versiculo` após renderizar (sem `.clone()`).
    let id = versiculo.id;
    let referencia = {
        let abreviacao = app
            .livros
            .iter()
            .find(|l| l.id == versiculo.livro_id)
            .map(|l| l.abreviacao.as_str())
            .unwrap_or(nome_livro);
        crate::util::referencia(abreviacao, versiculo.capitulo, versiculo.numero)
    };
    let texto = versiculo.texto.as_str();
    let tamanho = app.tamanho_fonte.px() + 4.0;

    let topo = ui.cursor().min.y;
    let esquerda = ui.cursor().min.x;
    ui.horizontal(|ui| {
        ui.add_space(16.0);
        ui.vertical(|ui| {
            ui.label(
                egui::RichText::new("Versículo do dia")
                    .size(12.0)
                    .color(p.ink_soft),
            );
            ui.add_space(8.0);
            ui.label(
                egui::RichText::new(texto)
                    .font(egui::FontId::new(
                        tamanho,
                        egui::FontFamily::Name(theme::ESCRITURA.into()),
                    ))
                    .color(p.ink),
            );
            ui.add_space(8.0);
            if ui
                .button(
                    egui::RichText::new(&referencia)
                        .size(13.0)
                        .strong()
                        .color(p.gold),
                )
                .clicked()
            {
                *acao = Some(InicioAcao::AbrirVersiculo(id));
            }
        });
    });
    let fundo = ui.cursor().min.y;
    let altura = (fundo - topo - 4.0).max(0.0);
    ui.painter().rect_filled(
        egui::Rect::from_min_size(
            egui::pos2(esquerda + 2.0, topo + 2.0),
            egui::vec2(2.0, altura),
        ),
        0.0,
        p.gold,
    );
}

/// Saudação situada pelo horário local do leitor (#33). `chrono::Local`
/// resolve o fuso do sistema; ler `TZ` e assumir -3 estava errado em fusos
/// positivos e quando a variável não existe.
fn saudacao() -> &'static str {
    match Local::now().hour() {
        5..=11 => "Bom dia",
        12..=17 => "Boa tarde",
        18..=22 => "Boa noite",
        _ => "Boa madrugada",
    }
}
