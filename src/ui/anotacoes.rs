use eframe::egui;

use crate::app::{BibliaApp, Pagina};
use crate::data::models::Anotacao;
use crate::i18n::pt;
use crate::theme;

// `ORDEM` antes era `thread_local!` (#55); agora vive em `BibliaApp::ui.anotacoes_ordem`.

pub fn ui(ui: &mut egui::Ui, app: &mut BibliaApp) {
    let p = crate::theme::palette(app.tema_efetivo());

    ui.add_space(24.0);
    ui.label(
        egui::RichText::new(pt::PAGINA_ANOTACOES)
            .size(24.0)
            .strong()
            .color(p.ink),
    );
    ui.label(
        egui::RichText::new(pt::SUAS_REFLEXOES_SOBRE_A_ESCRITURA)
            .size(13.0)
            .color(p.ink_soft),
    );
    ui.add_space(18.0);

    if ui.button(pt::NOVA_ANOTACAO).clicked() {
        nova_anotacao(app);
    }
    ui.add_space(14.0);

    let fonte_campo = theme::font_id(app.familia_fonte, 14.0);
    ui.add_sized(
        [ui.available_width(), 36.0],
        egui::TextEdit::singleline(&mut app.anotacoes_termo)
            .hint_text(egui::RichText::new(pt::BUSCAR_NAS_ANOTACOES).color(p.ink_soft))
            .background_color(p.surface)
            .font(fonte_campo),
    );

    let ordem = app.ui.anotacoes_ordem;
    ui.add_space(10.0);
    ui.horizontal(|ui| {
        let rotulo = if ordem == 0 {
            "Ordenar: mais recentes"
        } else {
            "Ordenar: referência"
        };
        if ui.button(rotulo).clicked() {
            app.ui.anotacoes_ordem = if ordem == 0 { 1 } else { 0 };
        }
        ui.label(
            egui::RichText::new(format!("{} anotações", app.anotacoes.len()))
                .size(12.0)
                .color(p.ink_soft),
        );
    });
    ui.add_space(12.0);
    ui.separator();
    ui.add_space(12.0);

    // #60 `normalizar` consistente (minúsculas sem diacríticos), não só lowercase.
    let termo = crate::util::normalizar(app.anotacoes_termo.trim());
    let mut itens: Vec<Anotacao> = app
        .anotacoes
        .iter()
        .filter(|a| {
            termo.is_empty()
                || crate::util::normalizar(&a.titulo).contains(termo.as_str())
                || crate::util::normalizar(&a.conteudo).contains(termo.as_str())
                || crate::util::normalizar(&a.texto).contains(termo.as_str())
                || crate::util::normalizar(&a.livro_nome).contains(termo.as_str())
        })
        .cloned()
        .collect();
    if ordem == 0 {
        itens.sort_by(|a, b| b.atualizado_em.cmp(&a.atualizado_em));
    } else {
        itens.sort_by(|a, b| {
            (&a.livro_nome, a.capitulo, a.versiculo_numero).cmp(&(
                &b.livro_nome,
                b.capitulo,
                b.versiculo_numero,
            ))
        });
    }

    if itens.is_empty() {
        if app.anotacoes.is_empty() {
            ui.label(
                egui::RichText::new(
                    "Nenhuma anotação ainda. Escolha um versículo e escreva o que ele desperta em você.",
                )
                .size(13.0)
                .color(p.ink_soft),
            );
            ui.add_space(10.0);
            if ui.button(pt::IR_PARA_A_BIBLIA).clicked() {
                app.navegar(Pagina::Biblia);
            }
        } else {
            ui.label(
                egui::RichText::new(pt::NENHUMA_ANOTACAO_CORRESPONDE_A_BUSCA)
                    .size(13.0)
                    .color(p.ink_soft),
            );
        }
        ui.add_space(24.0);
        return;
    }

    for a in &itens {
        let versiculo_id = a.versiculo_id;
        let anotacao_id = a.id;
        let titulo = a.titulo.clone();
        let referencia = crate::util::referencia(&a.abreviacao, a.capitulo, a.versiculo_numero);
        let trecho = crate::util::truncar(&a.texto, 150);
        let conteudo = crate::util::truncar(&a.conteudo, 180);
        let quando = crate::util::data_relativa(&a.atualizado_em);

        ui.label(egui::RichText::new(titulo).size(15.0).strong().color(p.ink));
        ui.horizontal(|ui| {
            ui.label(
                egui::RichText::new(referencia)
                    .size(12.0)
                    .strong()
                    .color(p.gold),
            );
            ui.label(egui::RichText::new(quando).size(12.0).color(p.ink_soft));
        });
        ui.label(
            egui::RichText::new(format!("“{}”", trecho))
                .italics()
                .size(12.0)
                .color(p.ink_soft),
        );
        ui.label(egui::RichText::new(conteudo).size(13.0).color(p.ink));
        ui.horizontal_wrapped(|ui| {
            for tag in &a.tags {
                ui.label(
                    egui::RichText::new(format!("#{tag}"))
                        .size(11.0)
                        .color(p.ink_soft),
                );
                if ui.small_button("x").clicked() {
                    app.remover_tag_anotacao(anotacao_id, tag);
                }
            }
            if app.ui.anotacao_tag_edicao == Some(anotacao_id) {
                let mut texto_tag = std::mem::take(&mut app.ui.anotacao_tag_nova);
                let resp = ui.add(
                    egui::TextEdit::singleline(&mut texto_tag)
                        .hint_text(pt::NOVA_TAG)
                        .desired_width(120.0),
                );
                app.ui.anotacao_tag_nova = texto_tag;
                let pode = !app.ui.anotacao_tag_nova.trim().is_empty();
                let enter = resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                if ui
                    .add_enabled(pode, egui::Button::new(pt::ADICIONAR))
                    .clicked()
                    || (enter && pode)
                {
                    let tag = app.ui.anotacao_tag_nova.trim().to_owned();
                    app.adicionar_tag_anotacao(anotacao_id, &tag);
                    app.ui.anotacao_tag_edicao = None;
                    app.ui.anotacao_tag_nova.clear();
                }
                if ui.button(pt::CANCELAR).clicked() {
                    app.ui.anotacao_tag_edicao = None;
                    app.ui.anotacao_tag_nova.clear();
                }
            } else if ui.small_button("+ tag").clicked() {
                app.ui.anotacao_tag_edicao = Some(anotacao_id);
                app.ui.anotacao_tag_nova.clear();
            }
        });
        ui.horizontal(|ui| {
            if ui.button(pt::EDITAR).clicked() {
                app.editar_anotacao(versiculo_id, Some(anotacao_id));
            }
            if ui.button(pt::VER_VERSICULO).clicked() {
                app.abrir_versiculo(versiculo_id);
            }
            if ui.button(pt::REMOVER).clicked() {
                match app.db.remover_anotacao(anotacao_id) {
                    Ok(()) => {
                        app.set_status("Anotação removida.");
                        app.recarregar_colecoes_avisando();
                    }
                    Err(e) => app.set_status(format!("Não foi possível remover a anotação: {}", e)),
                }
            }
        });
        ui.add_space(8.0);
        ui.separator();
        ui.add_space(12.0);
    }
    ui.add_space(24.0);
}

fn nova_anotacao(app: &mut BibliaApp) {
    let versiculo_id = app
        .versiculo_sel
        .and_then(|n| app.versiculos.iter().find(|v| v.numero == n))
        .or_else(|| app.versiculos.first())
        .map(|v| v.id);
    match versiculo_id {
        Some(id) => app.editar_anotacao(id, None),
        None => {
            app.navegar(Pagina::Biblia);
            app.set_status("Escolha um versículo na Bíblia para escrever uma anotação.");
        }
    }
}
