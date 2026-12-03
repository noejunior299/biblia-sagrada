//! Histórico de leitura (#30).
//!
//! Duas seções — capítulos lidos e versículos visitados — com busca local,
//! ordenação simples, remoção individual e limpeza confirmada. O estado das
//! duas listas vem dos caches do app (#56): sem consulta SQLite nem `.clone()`
//! por frame; índices filtrados evitam clonar os itens.

use eframe::egui;

use crate::app::{BibliaApp, Pagina};
use crate::theme::{self, Palette};

thread_local! {
    /// Busca local, compartilhada pelas duas seções.
    static TERMO: std::cell::RefCell<String> = const { std::cell::RefCell::new(String::new()) };
    /// 0 = mais recentes, 1 = mais antigos.
    static ORDEM: std::cell::Cell<u8> = const { std::cell::Cell::new(0) };
    /// A confirmação de "Limpar histórico" vive fora do App (que não tem campo
    /// para ela) e só é exibida depois do clique no botão.
    static CONFIRMAR_LIMPEZA: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

pub fn ui(ui: &mut egui::Ui, app: &mut BibliaApp) {
    let p = theme::palette(app.tema_efetivo());

    let termo = TERMO.with(|t| t.borrow().clone());

    ui.add_space(24.0);
    ui.label(
        egui::RichText::new("Histórico")
            .size(24.0)
            .strong()
            .color(p.ink),
    );
    ui.label(
        egui::RichText::new("Capítulos e versículos que você visitou.")
            .size(13.0)
            .color(p.ink_soft),
    );
    ui.add_space(18.0);

    // Um único estado vazio quando não há nada registrado: nunca duas
    // mensagens concorrentes nas duas seções (#30).
    if app.historico.is_empty() && app.historico_versiculos.is_empty() && termo.trim().is_empty() {
        vazio(
            ui,
            app,
            &p,
            "Seu histórico está vazio. Abra um capítulo ou um versículo para começar.",
        );
        return;
    }

    let fonte_campo = theme::font_id(app.familia_fonte, 14.0);
    let mut campo_termo = termo.clone();
    ui.add_sized(
        [ui.available_width(), 36.0],
        egui::TextEdit::singleline(&mut campo_termo)
            .hint_text(egui::RichText::new("Buscar no histórico").color(p.ink_soft))
            .background_color(p.surface)
            .font(fonte_campo),
    );
    TERMO.with(|t| *t.borrow_mut() = campo_termo.clone());

    let ordem = ORDEM.get();
    ui.add_space(10.0);
    ui.horizontal(|ui| {
        let rotulo = if ordem == 0 {
            "Ordenar: mais recentes"
        } else {
            "Ordenar: mais antigos"
        };
        if ui.button(rotulo).clicked() {
            ORDEM.set(if ordem == 0 { 1 } else { 0 });
        }
        ui.label(
            egui::RichText::new(format!(
                "{} capítulos e {} versículos",
                app.historico.len(),
                app.historico_versiculos.len()
            ))
            .size(12.0)
            .color(p.ink_soft),
        );
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if ui
                .button(egui::RichText::new("Limpar histórico").color(p.wine))
                .on_hover_text("Apaga capítulos e versículos visitados")
                .clicked()
            {
                CONFIRMAR_LIMPEZA.set(true);
            }
        });
    });
    ui.add_space(12.0);
    ui.separator();
    ui.add_space(12.0);

    let agulha = crate::util::normalizar(campo_termo.trim());
    // #56: filtra por índice; nada de `.cloned()` por frame.
    let mut capitulos_filtrados: Vec<usize> = app
        .historico
        .iter()
        .enumerate()
        .filter(|(_, h)| {
            agulha.is_empty()
                || crate::util::normalizar(&h.livro_nome).contains(agulha.as_str())
                || crate::util::normalizar(&h.abreviacao).contains(agulha.as_str())
                || crate::util::normalizar(&h.capitulo.to_string()).contains(agulha.as_str())
        })
        .map(|(i, _)| i)
        .collect();
    let mut versiculos_filtrados: Vec<usize> = app
        .historico_versiculos
        .iter()
        .enumerate()
        .filter(|(_, v)| {
            agulha.is_empty()
                || crate::util::normalizar(&v.livro_nome).contains(agulha.as_str())
                || crate::util::normalizar(&v.abreviacao).contains(agulha.as_str())
                || crate::util::normalizar(&v.texto).contains(agulha.as_str())
                || crate::util::normalizar(&crate::util::referencia(
                    &v.abreviacao,
                    v.capitulo,
                    v.numero,
                ))
                .contains(agulha.as_str())
        })
        .map(|(i, _)| i)
        .collect();

    // `app.historico` vem ordenado do banco; re-ordena por referência via índice.
    if ordem == 0 {
        capitulos_filtrados.sort_by(|&a, &b| {
            app.historico[b]
                .acessado_em
                .cmp(&app.historico[a].acessado_em)
                .then_with(|| app.historico[b].id.cmp(&app.historico[a].id))
        });
        versiculos_filtrados.sort_by(|&a, &b| {
            app.historico_versiculos[b]
                .acessado_em
                .cmp(&app.historico_versiculos[a].acessado_em)
                .then_with(|| {
                    app.historico_versiculos[b]
                        .id
                        .cmp(&app.historico_versiculos[a].id)
                })
        });
    } else {
        capitulos_filtrados.sort_by(|&a, &b| {
            app.historico[a]
                .acessado_em
                .cmp(&app.historico[b].acessado_em)
                .then_with(|| app.historico[a].id.cmp(&app.historico[b].id))
        });
        versiculos_filtrados.sort_by(|&a, &b| {
            app.historico_versiculos[a]
                .acessado_em
                .cmp(&app.historico_versiculos[b].acessado_em)
                .then_with(|| {
                    app.historico_versiculos[a]
                        .id
                        .cmp(&app.historico_versiculos[b].id)
                })
        });
    }

    if capitulos_filtrados.is_empty() && versiculos_filtrados.is_empty() {
        // Há histórico, mas a busca não encontrou nada: uma só mensagem e um
        // caminho de volta, em vez de dois estados vazios.
        ui.label(
            egui::RichText::new("Nenhum item corresponde à busca.")
                .size(13.0)
                .color(p.ink_soft),
        );
        ui.add_space(8.0);
        if ui.button("Limpar busca").clicked() {
            TERMO.with(|t| t.borrow_mut().clear());
        }
    } else {
        secao_capitulos(ui, app, &p, &capitulos_filtrados);
        ui.add_space(28.0);
        secao_versiculos(ui, app, &p, &versiculos_filtrados);
    }
    ui.add_space(24.0);

    if CONFIRMAR_LIMPEZA.get() {
        confirmar_limpeza(ui, app, &p);
    }
}

fn secao_capitulos(ui: &mut egui::Ui, app: &mut BibliaApp, p: &Palette, itens: &[usize]) {
    titulo(ui, "Capítulos lidos", p);
    if itens.is_empty() {
        ui.label(
            egui::RichText::new("Nenhum capítulo registrado. Abra um capítulo na Bíblia.")
                .size(13.0)
                .color(p.ink_soft),
        );
        return;
    }

    let mut acao: Option<(i64, i32, i64)> = None; // (livro_id, capitulo, id_remover; -1 = abrir)
    for &i in itens {
        let h = &app.historico[i];
        let referencia = format!("{} {}", h.abreviacao, h.capitulo);
        let quando = crate::util::data_relativa(&h.acessado_em);
        // Trecho cacheado no app; nada de `versiculos(...)` por frame (#56).
        let trecho = app.historico_trecho(h.livro_id, h.capitulo);
        let id = h.id;
        let livro_id = h.livro_id;
        let capitulo = h.capitulo;

        ui.label(
            egui::RichText::new(referencia)
                .size(13.0)
                .strong()
                .color(p.gold),
        );
        ui.horizontal(|ui| {
            ui.label(
                egui::RichText::new(&h.livro_nome)
                    .size(12.0)
                    .color(p.ink_soft),
            );
            ui.label(egui::RichText::new(quando).size(12.0).color(p.ink_soft));
        });
        ui.label(
            egui::RichText::new(trecho)
                .font(escritura(14.0))
                .color(p.ink),
        );
        ui.horizontal(|ui| {
            if ui.button("Abrir").clicked() {
                acao = Some((livro_id, capitulo, -1));
            }
            if ui
                .button(egui::RichText::new("Remover").color(p.wine))
                .clicked()
            {
                acao = Some((livro_id, capitulo, id));
            }
        });
        ui.add_space(8.0);
        ui.separator();
        ui.add_space(10.0);
    }
    // h `&app.historico[i]` não vive além do loop.
    match acao {
        Some((livro_id, capitulo, -1)) => app.ir_para(livro_id, capitulo, None),
        Some((_, _, id)) => app.remover_historico(id),
        None => {}
    }
}

fn secao_versiculos(ui: &mut egui::Ui, app: &mut BibliaApp, p: &Palette, itens: &[usize]) {
    titulo(ui, "Versículos visitados", p);
    if itens.is_empty() {
        ui.label(
            egui::RichText::new(
                "Nenhum versículo visitado. Abra um versículo pela busca ou pela leitura.",
            )
            .size(13.0)
            .color(p.ink_soft),
        );
        return;
    }

    let mut acao: Option<(i64, i64)> = None; // (versiculo_id, id_remover; -1 = abrir)
    for &i in itens {
        let v = &app.historico_versiculos[i];
        let referencia = crate::util::referencia(&v.abreviacao, v.capitulo, v.numero);
        let trecho = crate::util::truncar(&v.texto, 110);
        let quando = crate::util::data_relativa(&v.acessado_em);
        let id = v.id;
        let versiculo_id = v.versiculo_id;

        ui.label(
            egui::RichText::new(referencia)
                .size(13.0)
                .strong()
                .color(p.gold),
        );
        ui.horizontal(|ui| {
            ui.label(
                egui::RichText::new(&v.livro_nome)
                    .size(12.0)
                    .color(p.ink_soft),
            );
            ui.label(egui::RichText::new(quando).size(12.0).color(p.ink_soft));
        });
        ui.label(
            egui::RichText::new(trecho)
                .font(escritura(14.0))
                .color(p.ink),
        );
        ui.horizontal(|ui| {
            if ui.button("Abrir").clicked() {
                acao = Some((versiculo_id, -1));
            }
            if ui
                .button(egui::RichText::new("Remover").color(p.wine))
                .clicked()
            {
                acao = Some((versiculo_id, id));
            }
        });
        ui.add_space(8.0);
        ui.separator();
        ui.add_space(10.0);
    }
    match acao {
        Some((versiculo_id, -1)) => app.abrir_versiculo(versiculo_id),
        Some((_, id)) => app.remover_historico_versiculo(id),
        None => {}
    }
}

fn titulo(ui: &mut egui::Ui, texto: &str, p: &Palette) {
    ui.label(egui::RichText::new(texto).size(16.0).strong().color(p.ink));
    ui.add_space(6.0);
    ui.separator();
    ui.add_space(10.0);
}

fn escritura(size: f32) -> egui::FontId {
    egui::FontId::new(size, egui::FontFamily::Name(theme::ESCRITURA.into()))
}

fn vazio(ui: &mut egui::Ui, app: &mut BibliaApp, p: &Palette, mensagem: &str) {
    ui.label(egui::RichText::new(mensagem).size(13.0).color(p.ink_soft));
    ui.add_space(10.0);
    if ui.button("Abrir a Bíblia").clicked() {
        app.navegar(Pagina::Biblia);
    }
    ui.add_space(24.0);
}

/// Modal de confirmação: nada é apagado antes do usuário confirmar. Favoritos
/// e anotações ficam intactos — `limpar_historico` só toca as duas tabelas.
fn confirmar_limpeza(ui: &mut egui::Ui, app: &mut BibliaApp, p: &Palette) {
    let mut cancelar = false;
    let mut limpar = false;

    let resposta = egui::containers::Modal::new(egui::Id::new("limpar-historico"))
        .frame(egui::Frame {
            inner_margin: egui::Margin::symmetric(20, 16),
            fill: p.surface,
            stroke: egui::Stroke::new(1.0_f32, p.rule),
            corner_radius: egui::CornerRadius::ZERO,
            ..Default::default()
        })
        .show(ui.ctx(), |ui| {
            ui.set_min_width(380.0);
            ui.label(
                egui::RichText::new("Limpar histórico")
                    .size(19.0)
                    .strong()
                    .color(p.ink),
            );
            ui.add_space(10.0);
            ui.label(
                egui::RichText::new(
                    "Isso apaga todos os capítulos e versículos visitados. Favoritos e anotações não são afetados.",
                )
                .size(13.0)
                .color(p.ink),
            );
            ui.add_space(14.0);
            ui.horizontal(|ui| {
                if ui.button("Cancelar").clicked() {
                    cancelar = true;
                }
                if ui
                    .button(egui::RichText::new("Limpar tudo").color(p.wine))
                    .clicked()
                {
                    limpar = true;
                }
            });
        });

    if resposta.should_close() {
        cancelar = true;
    }
    if cancelar {
        CONFIRMAR_LIMPEZA.set(false);
    }
    if limpar {
        app.limpar_historico();
        TERMO.with(|t| t.borrow_mut().clear());
        ORDEM.set(0);
        CONFIRMAR_LIMPEZA.set(false);
    }
}
