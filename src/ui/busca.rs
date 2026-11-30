use eframe::egui;

use crate::app::BibliaApp;
use crate::data::models::Testamento;
use crate::theme;

pub fn ui(ui: &mut egui::Ui, app: &mut BibliaApp) {
    let p = crate::theme::palette(app.tema);

    ui.add_space(24.0);
    ui.label(
        egui::RichText::new("Buscar na Bíblia")
            .size(24.0)
            .strong()
            .color(p.ink),
    );
    ui.label(
        egui::RichText::new("Encontre versículos por palavras ou frases.")
            .size(13.0)
            .color(p.ink_soft),
    );
    ui.add_space(18.0);

    let fonte_campo = theme::font_id(app.familia_fonte, app.tamanho_fonte.px());
    let campo = ui.add_sized(
        [ui.available_width(), 44.0],
        egui::TextEdit::singleline(&mut app.busca_termo)
            .hint_text("Palavras ou frases para buscar")
            .font(fonte_campo),
    );
    if campo.changed() {
        agendar(app);
    }

    ui.add_space(12.0);
    ui.horizontal_wrapped(|ui| {
        let livros: Vec<(i64, String)> =
            app.livros.iter().map(|l| (l.id, l.nome.clone())).collect();
        let mut livro = app.busca_livro;
        let mut testamento = app.busca_testamento;
        let mut exata = app.busca_exata;
        let mut mudou = false;

        let selecionado = livro
            .and_then(|id| livros.iter().find(|(i, _)| *i == id))
            .map(|(_, n)| n.clone())
            .unwrap_or_else(|| "Todos os livros".to_string());
        egui::ComboBox::from_id_salt("busca-livro")
            .selected_text(selecionado)
            .width(180.0)
            .show_ui(ui, |ui| {
                if ui
                    .selectable_label(livro.is_none(), "Todos os livros")
                    .clicked()
                {
                    livro = None;
                    mudou = true;
                }
                for (id, nome) in &livros {
                    if ui.selectable_label(livro == Some(*id), nome).clicked() {
                        livro = Some(*id);
                        mudou = true;
                    }
                }
            });

        let testamento_atual = match testamento {
            Some(Testamento::Antigo) => "Antigo",
            Some(Testamento::Novo) => "Novo",
            None => "Qualquer testamento",
        };
        egui::ComboBox::from_id_salt("busca-testamento")
            .selected_text(testamento_atual)
            .width(160.0)
            .show_ui(ui, |ui| {
                if ui
                    .selectable_label(testamento.is_none(), "Qualquer testamento")
                    .clicked()
                {
                    testamento = None;
                    mudou = true;
                }
                if ui
                    .selectable_label(testamento == Some(Testamento::Antigo), "Antigo")
                    .clicked()
                {
                    testamento = Some(Testamento::Antigo);
                    mudou = true;
                }
                if ui
                    .selectable_label(testamento == Some(Testamento::Novo), "Novo")
                    .clicked()
                {
                    testamento = Some(Testamento::Novo);
                    mudou = true;
                }
            });

        if ui.checkbox(&mut exata, "Busca exata").clicked() {
            mudou = true;
        }
        if ui.button("Limpar filtros").clicked() {
            livro = None;
            testamento = None;
            exata = false;
            mudou = true;
        }

        if mudou {
            app.busca_livro = livro;
            app.busca_testamento = testamento;
            app.busca_exata = exata;
            agendar(app);
        }
    });

    ui.add_space(20.0);
    ui.separator();
    ui.add_space(14.0);

    let termo = app.busca_termo.trim().to_string();
    let resultados = app.busca_resultados.clone();

    if termo.chars().count() < 3 {
        ui.label(
            egui::RichText::new("Digite ao menos três caracteres para encontrar versículos.")
                .size(13.0)
                .color(p.ink_soft),
        );
    } else if app.busca_pendente.is_some() {
        ui.label(
            egui::RichText::new("Buscando…")
                .size(13.0)
                .color(p.ink_soft),
        );
    } else if resultados.is_empty() {
        ui.label(
            egui::RichText::new(
                "Nenhum versículo encontrado. Tente outro termo ou remova os filtros.",
            )
            .size(13.0)
            .color(p.ink_soft),
        );
    } else {
        ui.label(
            egui::RichText::new(format!("{} versículos para “{}”", resultados.len(), termo))
                .size(13.0)
                .color(p.ink_soft),
        );
        ui.add_space(10.0);

        for r in &resultados {
            ui.horizontal(|ui| {
                ui.label(
                    egui::RichText::new(crate::util::referencia(
                        &r.abreviacao,
                        r.capitulo,
                        r.versiculo_numero,
                    ))
                    .size(12.0)
                    .strong()
                    .color(p.gold),
                );
                ui.label(
                    egui::RichText::new(&r.livro_nome)
                        .size(12.0)
                        .color(p.ink_soft),
                );
            });
            crate::util::destacar(
                ui,
                &r.texto,
                &termo,
                egui::TextStyle::Name(theme::ESCRITURA.into()),
                p.ink,
            );
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                if ui.button("Ler").clicked() {
                    app.abrir_versiculo(r.versiculo_id);
                }
                let favorito = app.favoritos_ids.contains(&r.versiculo_id);
                let rotulo = if favorito {
                    "Remover favorito"
                } else {
                    "Favoritar"
                };
                if ui.button(rotulo).clicked() {
                    app.toggle_favorito(r.versiculo_id);
                }
                if ui.button("Anotar").clicked() {
                    app.editar_anotacao(r.versiculo_id, None);
                }
            });
            ui.add_space(6.0);
            ui.separator();
            ui.add_space(10.0);
        }
    }
    ui.add_space(24.0);
}

/// Marca o instante em que o termo/filtro mudou. O coordenador aplica o
/// debounce de 500 ms e chama `executar_busca` quando esse prazo se esgota.
fn agendar(app: &mut BibliaApp) {
    app.busca_executada = false;
    app.busca_resultados.clear();
    app.busca_pendente = Some(std::time::Instant::now());
}
