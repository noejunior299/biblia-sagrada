use eframe::egui;

use crate::app::{BibliaApp, Pagina};
use crate::data::models::Favorito;
use crate::theme;

thread_local! {
    // 0 = mais recentes, 1 = referência.
    static ORDEM: std::cell::Cell<u8> = const { std::cell::Cell::new(0) };
}

pub fn ui(ui: &mut egui::Ui, app: &mut BibliaApp) {
    let p = theme::palette(app.tema_efetivo());

    ui.add_space(24.0);
    ui.label(
        egui::RichText::new("Favoritos")
            .size(24.0)
            .strong()
            .color(p.ink),
    );
    ui.label(
        egui::RichText::new("Os versículos que você guardou.")
            .size(13.0)
            .color(p.ink_soft),
    );
    ui.add_space(18.0);

    let fonte_campo = theme::font_id(app.familia_fonte, 14.0);
    ui.add_sized(
        [ui.available_width(), 36.0],
        egui::TextEdit::singleline(&mut app.favoritos_termo)
            .hint_text(egui::RichText::new("Buscar nos favoritos").color(p.ink_soft))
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
            egui::RichText::new(format!("{} guardados", app.favoritos.len()))
                .size(12.0)
                .color(p.ink_soft),
        );
    });
    ui.add_space(12.0);
    ui.separator();
    ui.add_space(12.0);

    let termo = app.favoritos_termo.trim().to_lowercase();
    // #56: `Vec<&Favorito>`, sem `.cloned()` por frame.
    let mut itens: Vec<&Favorito> = app
        .favoritos
        .iter()
        .filter(|f| {
            termo.is_empty()
                || f.texto.to_lowercase().contains(termo.as_str())
                || f.livro_nome.to_lowercase().contains(termo.as_str())
                || crate::util::referencia(&f.abreviacao, f.capitulo, f.versiculo_numero)
                    .to_lowercase()
                    .contains(termo.as_str())
        })
        .collect();
    if ordem == 0 {
        itens.sort_by(|a, b| b.criado_em.cmp(&a.criado_em));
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
        if app.favoritos.is_empty() {
            ui.label(
                egui::RichText::new(
                    "Nenhum favorito ainda. Toque no coração ao lado de um versículo para guardá-lo aqui.",
                )
                .size(13.0)
                .color(p.ink_soft),
            );
            ui.add_space(10.0);
            if ui.button("Abrir a Bíblia").clicked() {
                app.navegar(Pagina::Biblia);
            }
        } else {
            ui.label(
                egui::RichText::new("Nenhum favorito corresponde à busca.")
                    .size(13.0)
                    .color(p.ink_soft),
            );
        }
        ui.add_space(24.0);
        return;
    }

    let corpo_tamanho = app.tamanho_fonte.px() + 2.0;
    // #56: `&str`, sem `.clone()`; `FontId` construído por uso; ações adiadas.
    let mut acao: Option<(u8, i64)> = None; // 0=ler,1=copiar,2=remover
    for f in &itens {
        let id = f.versiculo_id;
        let referencia = crate::util::referencia(&f.abreviacao, f.capitulo, f.versiculo_numero);
        let quando = crate::util::data_relativa(&f.criado_em);

        ui.label(
            egui::RichText::new(referencia)
                .size(13.0)
                .strong()
                .color(p.gold),
        );
        ui.label(
            egui::RichText::new(f.texto.as_str())
                .font(egui::FontId::new(
                    corpo_tamanho,
                    egui::FontFamily::Name(theme::ESCRITURA.into()),
                ))
                .color(p.ink),
        );
        ui.horizontal(|ui| {
            ui.label(egui::RichText::new(quando).size(12.0).color(p.ink_soft));
            if ui.button("Ler").clicked() {
                acao = Some((0, id));
            }
            if ui.button("Copiar").clicked() {
                acao = Some((1, id));
            }
            if ui.button("Remover").clicked() {
                acao = Some((2, id));
            }
        });
        ui.add_space(8.0);
        ui.separator();
        ui.add_space(12.0);
    }
    match acao {
        Some((0, id)) => app.abrir_versiculo(id),
        Some((1, id)) => app.copiar(id),
        Some((2, id)) => app.toggle_favorito(id),
        _ => {}
    }
    ui.add_space(24.0);
}
