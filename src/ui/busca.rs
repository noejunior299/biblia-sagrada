use eframe::egui;

use crate::app::BibliaApp;
use crate::data::models::Testamento;
use crate::theme;

pub fn ui(ui: &mut egui::Ui, app: &mut BibliaApp) {
    let p = crate::theme::palette(app.tema_efetivo());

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
            .hint_text(egui::RichText::new("Palavras ou frases para buscar").color(p.ink_soft))
            .background_color(p.surface)
            .font(fonte_campo),
    );
    if campo.changed() {
        agendar(app);
    }
    // O App só levanta a bandeira em Ctrl+K (ou "Buscar"): focar aqui evita
    // roubar o foco de outros campos quando o usuário apenas navega à página.
    if app.foco_busca {
        campo.request_focus();
        app.foco_busca = false;
    }

    ui.add_space(4.0);
    ui.label(
        egui::RichText::new("Você também pode buscar uma referência, como Gênesis 5,2.")
            .size(12.0)
            .color(p.ink_soft),
    );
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
        // O texto dos itens é explícito: o `override_text_color` global não
        // deve decidir a cor dos nomes de livros dentro do popup.
        egui::ComboBox::from_id_salt("busca-livro")
            .selected_text(egui::RichText::new(selecionado.as_str()).color(p.ink))
            .width(180.0)
            .show_ui(ui, |ui| {
                let todos = livro.is_none();
                let rotulo = if todos {
                    egui::RichText::new("Todos os livros")
                        .color(p.gold)
                        .strong()
                } else {
                    egui::RichText::new("Todos os livros").color(p.ink)
                };
                if ui.selectable_label(todos, rotulo).clicked() {
                    livro = None;
                    mudou = true;
                }
                for (id, nome) in &livros {
                    let ativo = livro == Some(*id);
                    let rotulo = if ativo {
                        egui::RichText::new(nome.as_str()).color(p.gold).strong()
                    } else {
                        egui::RichText::new(nome.as_str()).color(p.ink)
                    };
                    if ui.selectable_label(ativo, rotulo).clicked() {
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
            .selected_text(egui::RichText::new(testamento_atual).color(p.ink))
            .width(160.0)
            .show_ui(ui, |ui| {
                let opcoes = [
                    (None, "Qualquer testamento"),
                    (Some(Testamento::Antigo), "Antigo"),
                    (Some(Testamento::Novo), "Novo"),
                ];
                for (valor, nome) in opcoes {
                    let ativo = testamento == valor;
                    let rotulo = if ativo {
                        egui::RichText::new(nome).color(p.gold).strong()
                    } else {
                        egui::RichText::new(nome).color(p.ink)
                    };
                    if ui.selectable_label(ativo, rotulo).clicked() {
                        testamento = valor;
                        mudou = true;
                    }
                }
            });

        if ui
            .checkbox(&mut exata, egui::RichText::new("Busca exata").color(p.ink))
            .clicked()
        {
            mudou = true;
        }
        if ui
            .button(egui::RichText::new("Limpar filtros").color(p.ink))
            .clicked()
        {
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
        // #60: `total` real (sem truncamento silencioso) + página atual.
        let pagina = app.busca_pagina.max(1);
        let total_paginas = app.busca_total_paginas.max(1);
        ui.label(
            egui::RichText::new(format!(
                "{} de {} versículos para “{}” · página {}/{}",
                resultados.len(),
                app.busca_total,
                termo,
                pagina.min(total_paginas),
                total_paginas
            ))
            .size(13.0)
            .color(p.ink_soft),
        );
        ui.add_space(10.0);

        // ---- Escopo opcional (#60): inclui anotações/favoritos ----
        ui.horizontal_wrapped(|ui| {
            let escopos = [
                (crate::data::models::EscopoBusca::Versiculos, "Versículos"),
                (crate::data::models::EscopoBusca::Favoritos, "Favoritos"),
                (crate::data::models::EscopoBusca::Anotacoes, "Anotações"),
                (crate::data::models::EscopoBusca::Todos, "Tudo"),
            ];
            let atual = app.busca_escopo;
            let rotulo_atual = escopos
                .iter()
                .find(|(e, _)| *e == atual)
                .map(|(_, n)| *n)
                .unwrap_or("Versículos");
            egui::ComboBox::from_id_salt("busca-escopo")
                .selected_text(egui::RichText::new(rotulo_atual).color(p.ink))
                .width(150.0)
                .show_ui(ui, |ui| {
                    for (valor, nome) in escopos {
                        let ativo = app.busca_escopo == valor;
                        let rotulo = if ativo {
                            egui::RichText::new(nome).color(p.gold).strong()
                        } else {
                            egui::RichText::new(nome).color(p.ink)
                        };
                        if ui.selectable_label(ativo, rotulo).clicked() {
                            app.set_busca_escopo(valor);
                        }
                    }
                });
        });

        // ---- Paginação (#60) ----
        ui.add_space(8.0);
        ui.horizontal_wrapped(|ui| {
            let pode_voltar = app.busca_pagina > 1;
            let pode_avancar = app.busca_pagina < app.busca_total_paginas.max(1);
            if ui
                .add_enabled(pode_voltar, egui::Button::new("Página anterior"))
                .clicked()
            {
                app.busca_pagina_anterior();
            }
            ui.label(
                egui::RichText::new(format!(
                    "Página {} de {}",
                    app.busca_pagina.max(1),
                    app.busca_total_paginas.max(1)
                ))
                .size(12.0)
                .color(p.ink_soft),
            );
            if ui
                .add_enabled(pode_avancar, egui::Button::new("Próxima página"))
                .clicked()
            {
                app.busca_pagina_proxima();
            }
        });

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
    app.busca_pagina = 1; // #60: nova busca volta à primeira página
    app.busca_pendente = Some(std::time::Instant::now());
}
