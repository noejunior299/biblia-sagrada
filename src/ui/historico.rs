//! Histórico de leitura (#30).
//!
//! Duas seções — capítulos lidos e versículos visitados — com busca local,
//! ordenação simples, remoção individual e limpeza confirmada. As listas vêm
//! do cache de telas (#127), invalidado ao remover/limpar e ao abrir capítulo
//! ou versículo — nada é consultado no banco a cada frame.

use eframe::egui;

use crate::app::{BibliaApp, Pagina};
use crate::data::models::{Historico, HistoricoVersiculo};
use crate::i18n::pt;
use crate::theme::{self, Palette};

// O estado que antes vivia em `thread_local!` (#55) agora mora em `BibliaApp::ui`
// (`crate::ui::EstadoUi`): `historico_termo`, `historico_ordem`,
// `historico_confirmar_limpeza`.

pub fn ui(ui: &mut egui::Ui, app: &mut BibliaApp) {
    let p = theme::palette(app.tema_efetivo());

    // #53: `historico*` não são `unwrap_or_default()`. Em falha, avisamos e
    // NÃO mostramos "histórico vazio" como se não houvesse dados.
    let mut erro_leitura: Option<String> = None;
    // #127: cacheado no estado; invalidado nas mutações abaixo e ao abrir capítulos.
    let capitulos = match app.dados_em_cache("historico_capitulos", |db| db.historico()) {
        Ok(v) => v,
        Err(erro) => {
            app.set_status(format!("Não foi possível ler o histórico: {erro}."));
            erro_leitura = Some(format!("Histórico indisponível: {erro}"));
            Vec::new()
        }
    };
    let versiculos =
        match app.dados_em_cache("historico_versiculos", |db| db.historico_versiculos()) {
            Ok(v) => v,
            Err(erro) => {
                app.set_status(format!(
                    "Não foi possível ler os versículos visitados: {erro}."
                ));
                erro_leitura = Some(format!("Versículos visitados indisponíveis: {erro}"));
                Vec::new()
            }
        };
    // #55: estado antes em `thread_local!`, agora em `BibliaApp::ui`.
    let termo = app.ui.historico_termo.clone();

    ui.add_space(24.0);
    ui.label(
        egui::RichText::new(pt::PAGINA_HISTORICO)
            .size(24.0)
            .strong()
            .color(p.ink),
    );
    ui.label(
        egui::RichText::new(pt::CAPITULOS_E_VERSICULOS_QUE_VOCE_VISITOU)
            .size(13.0)
            .color(p.ink_soft),
    );
    ui.add_space(18.0);

    // #53: falha de leitura ≠ histórico vazio. Mostramos aviso não-bloqueante
    // e nunca renderizamos estado vazio como se não houvesse dados.
    if let Some(msg) = &erro_leitura {
        theme::aviso_erro(ui, msg);
    }

    // Um único estado vazio quando não há nada registrado: nunca duas
    // mensagens concorrentes nas duas seções (#30).
    if erro_leitura.is_none()
        && capitulos.is_empty()
        && versiculos.is_empty()
        && termo.trim().is_empty()
    {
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
            .hint_text(egui::RichText::new(pt::BUSCAR_NO_HISTORICO).color(p.ink_soft))
            .background_color(p.surface)
            .font(fonte_campo),
    );
    app.ui.historico_termo = campo_termo.clone();

    let ordem = app.ui.historico_ordem;
    ui.add_space(10.0);
    ui.horizontal(|ui| {
        let rotulo = if ordem == 0 {
            "Ordenar: mais recentes"
        } else {
            "Ordenar: mais antigos"
        };
        if ui.button(rotulo).clicked() {
            app.ui.historico_ordem = if ordem == 0 { 1 } else { 0 };
        }
        ui.label(
            egui::RichText::new(format!(
                "{} capítulos e {} versículos",
                capitulos.len(),
                versiculos.len()
            ))
            .size(12.0)
            .color(p.ink_soft),
        );
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if ui
                .button(egui::RichText::new(pt::LIMPAR_HISTORICO).color(p.wine))
                .on_hover_text("Apaga capítulos e versículos visitados")
                .clicked()
            {
                app.ui.historico_confirmar_limpeza = true;
            }
        });
    });
    ui.add_space(12.0);
    ui.separator();
    ui.add_space(12.0);

    let agulha = crate::util::normalizar(campo_termo.trim());
    let mut capitulos_filtrados: Vec<Historico> = capitulos
        .iter()
        .filter(|h| {
            agulha.is_empty()
                || crate::util::normalizar(&h.livro_nome).contains(agulha.as_str())
                || crate::util::normalizar(&h.abreviacao).contains(agulha.as_str())
                || crate::util::normalizar(&h.capitulo.to_string()).contains(agulha.as_str())
        })
        .cloned()
        .collect();
    let mut versiculos_filtrados: Vec<HistoricoVersiculo> = versiculos
        .iter()
        .filter(|v| {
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
        .cloned()
        .collect();

    if ordem == 0 {
        capitulos_filtrados.sort_by(|a, b| {
            b.acessado_em
                .cmp(&a.acessado_em)
                .then_with(|| b.id.cmp(&a.id))
        });
        versiculos_filtrados.sort_by(|a, b| {
            b.acessado_em
                .cmp(&a.acessado_em)
                .then_with(|| b.id.cmp(&a.id))
        });
    } else {
        capitulos_filtrados.sort_by(|a, b| {
            a.acessado_em
                .cmp(&b.acessado_em)
                .then_with(|| a.id.cmp(&b.id))
        });
        versiculos_filtrados.sort_by(|a, b| {
            a.acessado_em
                .cmp(&b.acessado_em)
                .then_with(|| a.id.cmp(&b.id))
        });
    }

    if capitulos_filtrados.is_empty() && versiculos_filtrados.is_empty() {
        // Há histórico, mas a busca não encontrou nada: uma só mensagem e um
        // caminho de volta, em vez de dois estados vazios.
        ui.label(
            egui::RichText::new(pt::NENHUM_ITEM_CORRESPONDE_A_BUSCA)
                .size(13.0)
                .color(p.ink_soft),
        );
        ui.add_space(8.0);
        if ui.button(pt::LIMPAR_BUSCA).clicked() {
            app.ui.historico_termo.clear();
        }
    } else {
        secao_capitulos(ui, app, &p, &capitulos_filtrados);
        ui.add_space(28.0);
        secao_versiculos(ui, app, &p, &versiculos_filtrados);
    }
    ui.add_space(24.0);

    if app.ui.historico_confirmar_limpeza {
        confirmar_limpeza(ui, app, &p);
    }
}

fn secao_capitulos(ui: &mut egui::Ui, app: &mut BibliaApp, p: &Palette, itens: &[Historico]) {
    titulo(ui, "Capítulos lidos", p);
    if itens.is_empty() {
        ui.label(
            egui::RichText::new(pt::NENHUM_CAPITULO_REGISTRADO)
                .size(13.0)
                .color(p.ink_soft),
        );
        return;
    }

    for h in itens {
        let referencia = format!("{} {}", h.abreviacao, h.capitulo);
        let livro = h.livro_nome.clone();
        let quando = crate::util::data_relativa(&h.acessado_em);
        // #53: erro de leitura do versículo não é `.ok()` mascarado.
        let trecho = match app.db.versiculos(h.livro_id, h.capitulo) {
            Ok(v) => v
                .first()
                .map(|x| crate::util::truncar(&x.texto, 110))
                .unwrap_or_else(|| "Abra o capítulo para ler o texto.".to_owned()),
            Err(erro) => format!("(não foi possível ler o texto: {erro})"),
        };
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
            ui.label(egui::RichText::new(livro).size(12.0).color(p.ink_soft));
            ui.label(egui::RichText::new(quando).size(12.0).color(p.ink_soft));
        });
        ui.label(
            egui::RichText::new(trecho)
                .font(escritura(app, 14.0))
                .color(p.ink),
        );
        ui.horizontal(|ui| {
            if ui.button(pt::ABRIR).clicked() {
                app.ir_para(livro_id, capitulo, None);
            }
            if ui
                .button(egui::RichText::new(pt::REMOVER).color(p.wine))
                .clicked()
            {
                match app.db.remover_historico(id) {
                    Ok(()) => {
                        app.invalidar_cache_dados();
                        app.set_status("Capítulo removido do histórico.");
                    }
                    Err(e) => app.set_status(format!("Não foi possível remover o capítulo: {e}")),
                }
            }
        });
        ui.add_space(8.0);
        ui.separator();
        ui.add_space(10.0);
    }
}

fn secao_versiculos(
    ui: &mut egui::Ui,
    app: &mut BibliaApp,
    p: &Palette,
    itens: &[HistoricoVersiculo],
) {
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

    for v in itens {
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
                .font(escritura(app, 14.0))
                .color(p.ink),
        );
        ui.horizontal(|ui| {
            if ui.button(pt::ABRIR).clicked() {
                app.abrir_versiculo(versiculo_id);
            }
            if ui
                .button(egui::RichText::new(pt::REMOVER).color(p.wine))
                .clicked()
            {
                match app.db.remover_historico_versiculo(id) {
                    Ok(()) => {
                        app.invalidar_cache_dados();
                        app.set_status("Versículo removido do histórico.");
                    }
                    Err(e) => app.set_status(format!("Não foi possível remover o versículo: {e}")),
                }
            }
        });
        ui.add_space(8.0);
        ui.separator();
        ui.add_space(10.0);
    }
}

fn titulo(ui: &mut egui::Ui, texto: &str, p: &Palette) {
    ui.label(egui::RichText::new(texto).size(16.0).strong().color(p.ink));
    ui.add_space(6.0);
    ui.separator();
    ui.add_space(10.0);
}

fn escritura(_app: &BibliaApp, size: f32) -> egui::FontId {
    egui::FontId::new(size, egui::FontFamily::Name(theme::ESCRITURA.into()))
}

fn vazio(ui: &mut egui::Ui, app: &mut BibliaApp, p: &Palette, mensagem: &str) {
    ui.label(egui::RichText::new(mensagem).size(13.0).color(p.ink_soft));
    ui.add_space(10.0);
    if ui.button(pt::ABRIR_A_BIBLIA).clicked() {
        app.navegar(Pagina::Biblia);
    }
    ui.add_space(24.0);
}

/// Modal de confirmação: nada é apagado antes do usuário confirmar. Favoritos
/// e anotações ficam intactos — `limpar_historico` só toca as duas tabelas.
fn confirmar_limpeza(ui: &mut egui::Ui, app: &mut BibliaApp, p: &Palette) {
    let mut cancelar = false;
    let mut limpar = false;

    let resposta = egui::containers::Modal::new(egui::Id::unique("limpar-historico"))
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
                egui::RichText::new(pt::LIMPAR_HISTORICO)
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
                if ui.button(pt::CANCELAR).clicked() {
                    cancelar = true;
                }
                if ui
                    .button(egui::RichText::new(pt::LIMPAR_TUDO).color(p.wine))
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
        app.ui.historico_confirmar_limpeza = false;
    }
    if limpar {
        match app.db.limpar_historico() {
            Ok(()) => {
                app.invalidar_cache_dados();
                app.set_status("Histórico limpo.");
                app.ui.historico_termo.clear();
                app.ui.historico_ordem = 0;
            }
            Err(e) => app.set_status(format!("Não foi possível limpar o histórico: {e}")),
        }
        app.ui.historico_confirmar_limpeza = false;
    }
}
