use eframe::egui;

use crate::app::{BibliaApp, Pagina};
use crate::data::models::Anotacao;
use crate::theme;

thread_local! {
    // 0 = mais recentes, 1 = referência.
    static ORDEM: std::cell::Cell<u8> = const { std::cell::Cell::new(0) };
}

pub fn ui(ui: &mut egui::Ui, app: &mut BibliaApp) {
    let p = crate::theme::palette(app.tema_efetivo());

    ui.add_space(24.0);
    ui.label(
        egui::RichText::new("Anotações")
            .size(24.0)
            .strong()
            .color(p.ink),
    );
    ui.label(
        egui::RichText::new("Suas reflexões sobre a Escritura.")
            .size(13.0)
            .color(p.ink_soft),
    );
    ui.add_space(18.0);

    if ui.button("Nova anotação").clicked() {
        nova_anotacao(app);
    }
    ui.add_space(14.0);

    let fonte_campo = theme::font_id(app.familia_fonte, 14.0);
    ui.add_sized(
        [ui.available_width(), 36.0],
        egui::TextEdit::singleline(&mut app.anotacoes_termo)
            .hint_text(egui::RichText::new("Buscar nas anotações").color(p.ink_soft))
            .background_color(p.surface)
            .font(fonte_campo),
    );

    let ordem = ORDEM.get();
    ui.add_space(10.0);
    ui.horizontal(|ui| {
        let rotulo = if ordem == 0 {
            "Ordenar: mais recentes"
        } else {
            "Ordenar: referência"
        };
        if ui.button(rotulo).clicked() {
            ORDEM.set(if ordem == 0 { 1 } else { 0 });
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

    let termo = app.anotacoes_termo.trim().to_lowercase();
    // #56: `Vec<&Anotacao>`, sem `.cloned()` por frame.
    let mut itens: Vec<&Anotacao> = app
        .anotacoes
        .iter()
        .filter(|a| {
            termo.is_empty()
                || a.titulo.to_lowercase().contains(termo.as_str())
                || a.conteudo.to_lowercase().contains(termo.as_str())
                || a.texto.to_lowercase().contains(termo.as_str())
                || a.livro_nome.to_lowercase().contains(termo.as_str())
        })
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
            if ui.button("Ir para a Bíblia").clicked() {
                app.navegar(Pagina::Biblia);
            }
        } else {
            ui.label(
                egui::RichText::new("Nenhuma anotação corresponde à busca.")
                    .size(13.0)
                    .color(p.ink_soft),
            );
        }
        ui.add_space(24.0);
        return;
    }

    // #56: `&str`, sem `.clone()`; ações adiadas.
    let mut acao: Option<(u8, i64, i64)> = None; // 0=editar,1=ver,2=remover; (_,versiculo,anotacao)
    for a in &itens {
        let versiculo_id = a.versiculo_id;
        let anotacao_id = a.id;
        let referencia = crate::util::referencia(&a.abreviacao, a.capitulo, a.versiculo_numero);
        let trecho = crate::util::truncar(&a.texto, 150);
        let conteudo = crate::util::truncar(&a.conteudo, 180);
        let quando = crate::util::data_relativa(&a.atualizado_em);

        ui.label(
            egui::RichText::new(a.titulo.as_str())
                .size(15.0)
                .strong()
                .color(p.ink),
        );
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
        ui.horizontal(|ui| {
            if ui.button("Editar").clicked() {
                acao = Some((0, versiculo_id, anotacao_id));
            }
            if ui.button("Ver versículo").clicked() {
                acao = Some((1, versiculo_id, anotacao_id));
            }
            if ui.button("Remover").clicked() {
                acao = Some((2, versiculo_id, anotacao_id));
            }
        });
        ui.add_space(8.0);
        ui.separator();
        ui.add_space(12.0);
    }
    match acao {
        Some((0, versiculo_id, anotacao_id)) => {
            app.editar_anotacao(versiculo_id, Some(anotacao_id))
        }
        Some((1, versiculo_id, _)) => app.abrir_versiculo(versiculo_id),
        Some((2, _, anotacao_id)) => app.remover_anotacao(anotacao_id),
        _ => {}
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
