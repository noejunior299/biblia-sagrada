use eframe::egui;

use crate::app::BibliaApp;
use crate::data::models::{ModoBusca, Testamento, LIMITE_BUSCA_MAXIMO};
use crate::i18n::pt;
use crate::theme;

/// Ditado por voz na busca (#177).
///
/// egui não expõe reconhecimento de fala e não há API estável de ditado no
/// Linux (nem ferramenta uniforme macOS/Windows via egui). Sem suporte do
/// sistema, o botão de microfone **nem aparece** — nada de botão quebrado
/// prometendo o que não entrega. Se um dia houver ditado do SO, este ponto
/// é onde ele entra: o texto reconhecido preenche `app.busca_termo`.
pub fn ditado_de_voz_disponivel() -> bool {
    false
}

pub fn ui(ui: &mut egui::Ui, app: &mut BibliaApp) {
    let p = crate::theme::palette(app.tema_efetivo());

    ui.add_space(24.0);
    ui.label(
        egui::RichText::new(pt::BUSCAR_NA_BIBLIA)
            .size(24.0)
            .strong()
            .color(p.ink),
    );
    ui.label(
        egui::RichText::new(pt::ENCONTRE_VERSICULOS_POR_PALAVRAS_OU_FRASES)
            .size(13.0)
            .color(p.ink_soft),
    );
    ui.add_space(18.0);

    let fonte_campo = theme::font_id(app.familia_fonte, app.tamanho_fonte.px());
    let campo = ui.add_sized(
        [ui.available_width(), 44.0],
        egui::TextEdit::singleline(&mut app.busca_termo)
            .hint_text(egui::RichText::new(pt::PALAVRAS_OU_FRASES_PARA_BUSCAR).color(p.ink_soft))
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
        egui::RichText::new(pt::DICA_BUSCAR_REFERENCIA)
            .size(12.0)
            .color(p.ink_soft),
    );
    // #177: microfone só onde o SO oferece ditado (hoje: em lugar nenhum —
    // ver `ditado_de_voz_disponivel`); sem suporte, nenhum botão na tela.
    if ditado_de_voz_disponivel() && ui.button(pt::BUSCAR_POR_VOZ).clicked() {
        app.set_status("Ditado de voz não disponível nesta plataforma.");
    }
    ui.add_space(12.0);
    // #56: `Vec<(i64, &str)>`; sem `.clone()` por frame.
    let livros: Vec<(i64, &str)> = app.livros.iter().map(|l| (l.id, l.nome.as_str())).collect();
    let mut mudou = false;
    let mut livro = app.busca_livro;
    let mut testamento = app.busca_testamento;
    let mut modo = app.busca_modo;

    ui.horizontal_wrapped(|ui| {
        let selecionado = livro
            .and_then(|id| livros.iter().find(|(i, _)| *i == id))
            .map(|(_, n)| (*n).to_owned())
            .unwrap_or_else(|| "Todos os livros".to_string());
        // O texto dos itens é explícito: o `override_text_color` global não
        // deve decidir a cor dos nomes de livros dentro do popup.
        egui::ComboBox::from_id_salt("busca-livro")
            .selected_text(egui::RichText::new(selecionado.as_str()).color(p.ink))
            .width(180.0)
            .show_ui(ui, |ui| {
                let todos = livro.is_none();
                let rotulo = if todos {
                    egui::RichText::new(pt::TODOS_OS_LIVROS)
                        .color(p.gold)
                        .strong()
                } else {
                    egui::RichText::new(pt::TODOS_OS_LIVROS).color(p.ink)
                };
                if ui.selectable_label(todos, rotulo).clicked() {
                    livro = None;
                    mudou = true;
                }
                for (id, nome) in &livros {
                    let ativo = livro == Some(*id);
                    let rotulo = if ativo {
                        egui::RichText::new(*nome).color(p.gold).strong()
                    } else {
                        egui::RichText::new(*nome).color(p.ink)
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

        egui::ComboBox::from_id_salt("busca-modo")
            .selected_text(match modo {
                ModoBusca::TodasAsPalavras => "Todas as palavras",
                ModoBusca::FraseExata => "Frase exata",
                ModoBusca::PalavrasProximas => "Palavras próximas",
            })
            .show_ui(ui, |ui| {
                for (valor, rotulo) in [
                    (ModoBusca::TodasAsPalavras, "Todas as palavras"),
                    (ModoBusca::FraseExata, "Frase exata"),
                    (ModoBusca::PalavrasProximas, "Palavras próximas"),
                ] {
                    if ui.selectable_value(&mut modo, valor, rotulo).clicked() {
                        mudou = true;
                    }
                }
            });
        if modo == ModoBusca::PalavrasProximas {
            ui.label(
                egui::RichText::new(pt::DISTANCIA)
                    .size(12.0)
                    .color(p.ink_soft),
            );
            if ui
                .add(egui::DragValue::new(&mut app.busca_distancia).range(1..=20))
                .changed()
            {
                mudou = true;
            }
        }
        if ui
            .button(egui::RichText::new(pt::LIMPAR_FILTROS).color(p.ink))
            .clicked()
        {
            livro = None;
            testamento = None;
            modo = ModoBusca::TodasAsPalavras;
            mudou = true;
        }
    });
    // #56: aplica após liberar o borrow de `app.livros`.
    if mudou {
        app.busca_livro = livro;
        app.busca_testamento = testamento;
        app.busca_modo = modo;
        agendar(app);
    }

    ui.add_space(20.0);
    ui.separator();
    ui.add_space(14.0);

    let termo = app.busca_termo.trim().to_string();
    // #60 P2: tamanho de página na UI.
    ui.horizontal(|ui| {
        ui.label(
            egui::RichText::new(pt::POR_PAGINA)
                .size(13.0)
                .color(p.ink_soft),
        );
        let atual = app.busca_limite;
        let texto = if atual == 0 {
            "Tudo".to_owned()
        } else {
            atual.to_string()
        };
        egui::ComboBox::from_id_salt("busca-tamanho-pagina")
            .selected_text(texto)
            .show_ui(ui, |ui| {
                for n in [20u32, 50, 100, 200, LIMITE_BUSCA_MAXIMO] {
                    if ui
                        .selectable_value(&mut app.busca_limite, n, n.to_string())
                        .clicked()
                    {
                        app.set_busca_limite(n);
                    }
                }
                if ui
                    .selectable_value(&mut app.busca_limite, 0, "Tudo")
                    .clicked()
                {
                    app.set_busca_limite(0);
                }
            });
    });
    ui.add_space(8.0);

    // #56: por referência; sem `app.busca_resultados.clone()`.
    let resultados = &app.busca_resultados;

    if termo.chars().count() < 3 {
        ui.label(
            egui::RichText::new(pt::DIGITE_TRES_CARACTERES)
                .size(13.0)
                .color(p.ink_soft),
        );
    } else if app.busca_pendente.is_some() {
        ui.label(
            egui::RichText::new(pt::BUSCANDO_RETICENCIAS)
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

        // #56: ações adiadas; `resultados` emprestado de `app`.
        let mut acao: Option<(u8, i64)> = None; // 0=abrir,1=favorito,2=anotar
        let mut ir_pagina: Option<u32> = None;
        for r in resultados {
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
                if ui.button(pt::LER).clicked() {
                    acao = Some((0, r.versiculo_id));
                }
                let favorito = app.favoritos_ids.contains(&r.versiculo_id);
                let rotulo = if favorito {
                    "Remover favorito"
                } else {
                    "Favoritar"
                };
                if ui.button(rotulo).clicked() {
                    acao = Some((1, r.versiculo_id));
                }
                if ui.button(pt::ANOTAR).clicked() {
                    acao = Some((2, r.versiculo_id));
                }
            });
            ui.add_space(6.0);
            ui.separator();
            ui.add_space(10.0);
        }
        // libera o borrow antes de mutar `app`.
        match acao {
            Some((0, id)) => app.abrir_versiculo(id),
            Some((1, id)) => app.toggle_favorito(id),
            Some((2, id)) => app.editar_anotacao(id, None),
            _ => {}
        }
        // #60 P2: paginação.
        ui.add_space(10.0);
        ui.horizontal(|ui| {
            let pagina = app.busca_pagina.max(1).min(total_paginas);
            if ui
                .add_enabled(pagina > 1, egui::Button::new(pt::PAGINA_ANTERIOR))
                .clicked()
            {
                ir_pagina = Some(pagina.saturating_sub(1));
            }
            ui.label(format!("página {pagina}/{total_paginas}"));
            if ui
                .add_enabled(
                    pagina < total_paginas,
                    egui::Button::new(pt::PROXIMA_PAGINA),
                )
                .clicked()
            {
                ir_pagina = Some(pagina + 1);
            }
        });
        if let Some(p) = ir_pagina {
            app.set_busca_pagina(p);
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
