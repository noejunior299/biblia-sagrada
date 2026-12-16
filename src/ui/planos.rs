//! Planos de leitura (#59 Fase 2): lista, progresso, checklist do dia.
//!
//! Toda a mutação de dados passa por métodos de `BibliaApp`; esta tela só
//! coleta ações e evita emprestar `app` enquanto desenha.

use eframe::egui;

use crate::app::BibliaApp;
use crate::theme::{self, ALVO_MINIMO};

enum Acao {
    Selecionar(i64),
    Iniciar,
    Reiniciar,
    DiaAnterior,
    ProximoDia,
    IrParaDia(i32),
    VoltarDiaAtual,
    Marcar {
        dia: i32,
        livro_id: i64,
        capitulo: i32,
        concluido: bool,
    },
    Ler(i64, i32),
    CriarPlano,
    RenomearPlano,
    AdicionarItem,
    RemoverItem(i32, i64, i32),
    RemoverPlano,
    ExportarIcs,
    AlternarPausa,
    AlternarRepetir,
    Mesclar,
}

pub fn ui(ui: &mut egui::Ui, app: &mut BibliaApp) {
    if !app.ui.plano_carregado {
        app.recarregar_planos();
    }
    let p = theme::palette(app.tema_efetivo());

    ui.add_space(24.0);
    ui.label(
        egui::RichText::new("Planos de leitura")
            .size(24.0)
            .strong()
            .color(p.ink),
    );
    ui.label(
        egui::RichText::new("Leve a Bíblia inteira em etapas, um dia de cada vez.")
            .size(13.0)
            .color(p.ink_soft),
    );
    ui.add_space(18.0);

    if app.ui.planos.is_empty() {
        ui.label(
            egui::RichText::new("Nenhum plano disponível no momento.")
                .size(13.0)
                .color(p.ink_soft),
        );
        ui.add_space(24.0);
        return;
    }

    let mut acao: Option<Acao> = None;
    let planos = app.ui.planos.clone();
    let selecionado = app.ui.plano_sel;
    let detalhe = selecionado
        .and_then(|id| planos.iter().find(|p| p.id == id))
        .cloned();
    let dia = app.ui.plano_dia.clone();
    let progresso = app.ui.plano_progresso.clone();
    let dia_visivel = app.ui.plano_dia_visivel;
    let confirmar_reinicio = app.ui.plano_confirmar_reinicio;
    let itens_editor = app.ui.plano_itens.clone();
    let livros_editor: Vec<(i64, String, i32)> = app
        .livros
        .iter()
        .map(|l| (l.id, l.nome.clone(), l.capitulos_total))
        .collect();

    ui.horizontal_top(|ui| {
        // Lista de planos.
        ui.vertical(|ui| {
            ui.set_width(250.0);
            ui.label(
                egui::RichText::new("Planos")
                    .size(13.0)
                    .strong()
                    .color(p.ink_soft),
            );
            ui.add_space(8.0);
            for plano in &planos {
                let ativo = Some(plano.id) == selecionado;
                let sufixo = if plano.embutido { "" } else { " · custom" };
                let rotulo = format!("{}{}", plano.nome, sufixo);
                if ui
                    .add_sized(
                        [ui.available_width(), ALVO_MINIMO],
                        egui::Button::new(rotulo).selected(ativo),
                    )
                    .clicked()
                {
                    acao = Some(Acao::Selecionar(plano.id));
                }
                ui.add_space(2.0);
            }
            ui.add_space(8.0);
            if ui.button("+ Criar plano").clicked() {
                acao = Some(Acao::CriarPlano);
            }
        });

        ui.add_space(16.0);
        ui.separator();
        ui.add_space(16.0);

        // Detalhe do plano selecionado.
        ui.vertical(|ui| {
            let Some(plano) = detalhe else {
                ui.label("Selecione um plano.");
                return;
            };

            ui.label(
                egui::RichText::new(&plano.nome)
                    .size(20.0)
                    .strong()
                    .color(p.ink),
            );
            if let Some(descricao) = &plano.descricao {
                ui.label(egui::RichText::new(descricao).size(13.0).color(p.ink_soft));
            }
            ui.add_space(10.0);

            if let Some(prog) = &progresso {
                ui.add(
                    egui::ProgressBar::new((prog.percentual / 100.0) as f32).text(format!(
                        "{:.0}% · {} de {} capítulos",
                        prog.percentual, prog.itens_concluidos, prog.total_itens
                    )),
                );
                ui.add_space(6.0);
                ui.label(
                    egui::RichText::new(format!(
                        "Dia {} de {} · {} dias concluídos · sequência de {} dia(s)",
                        prog.dia_atual, prog.total_dias, prog.dias_concluidos, prog.streak
                    ))
                    .size(12.0)
                    .color(p.ink_soft),
                );
            }

            ui.add_space(12.0);
            ui.horizontal_wrapped(|ui| {
                let min = egui::vec2(ALVO_MINIMO, ALVO_MINIMO);
                if plano.inicio.is_none() {
                    if theme::botao_primario(ui, "Iniciar plano", &p).clicked() {
                        acao = Some(Acao::Iniciar);
                    }
                } else {
                    let rotulo = if confirmar_reinicio {
                        "Confirmar reinício"
                    } else {
                        "Reiniciar plano"
                    };
                    if ui.add(egui::Button::new(rotulo).min_size(min)).clicked() {
                        acao = Some(Acao::Reiniciar);
                    }
                }
            });

            ui.add_space(14.0);
            ui.separator();
            ui.add_space(10.0);

            let total_dias = plano.total_dias.max(1);
            ui.horizontal(|ui| {
                if ui
                    .add_enabled(
                        dia_visivel > 1,
                        egui::Button::new(crate::i18n::pt::DIA_ANTERIOR)
                            .min_size(egui::vec2(ALVO_MINIMO, ALVO_MINIMO)),
                    )
                    .clicked()
                {
                    acao = Some(Acao::DiaAnterior);
                }
                ui.label(
                    egui::RichText::new(format!("Dia {dia_visivel} de {total_dias}"))
                        .size(13.0)
                        .strong()
                        .color(p.ink),
                );
                if ui
                    .add_enabled(
                        dia_visivel < total_dias,
                        egui::Button::new(crate::i18n::pt::PROXIMO_DIA)
                            .min_size(egui::vec2(ALVO_MINIMO, ALVO_MINIMO)),
                    )
                    .clicked()
                {
                    acao = Some(Acao::ProximoDia);
                }
            });
            // #179: saltar para um dia específico (só visualização; não mexe
            // em progresso nem streak) + voltar ao dia atual do calendário.
            ui.horizontal_wrapped(|ui| {
                ui.label(crate::i18n::pt::IR_PARA_DIA);
                app.ui.plano_dia_alvo = app.ui.plano_dia_alvo.clamp(1, total_dias.max(1));
                let resp_dia = ui.add(
                    egui::DragValue::new(&mut app.ui.plano_dia_alvo)
                        .range(1..=total_dias.max(1))
                        .speed(0.0),
                );
                crate::a11y::widget_info(
                    &resp_dia,
                    egui::Role::SpinButton,
                    "Dia do plano para saltar",
                    true,
                );
                if ui
                    .add(egui::Button::new("Ir").min_size(egui::vec2(ALVO_MINIMO, ALVO_MINIMO)))
                    .clicked()
                {
                    acao = Some(Acao::IrParaDia(app.ui.plano_dia_alvo));
                }
                if ui
                    .add(
                        egui::Button::new(crate::i18n::pt::VOLTAR_DIA_ATUAL)
                            .min_size(egui::vec2(ALVO_MINIMO, ALVO_MINIMO)),
                    )
                    .clicked()
                {
                    acao = Some(Acao::VoltarDiaAtual);
                }
            });
            ui.add_space(8.0);

            match &dia {
                Some(d) if !d.itens.is_empty() => {
                    for item in &d.itens {
                        ui.horizontal(|ui| {
                            let rotulo = if item.concluido {
                                "Desmarcar"
                            } else {
                                "Concluir"
                            };
                            if ui
                                .add(
                                    egui::Button::new(rotulo)
                                        .min_size(egui::vec2(ALVO_MINIMO.max(84.0), ALVO_MINIMO)),
                                )
                                .clicked()
                            {
                                acao = Some(Acao::Marcar {
                                    dia: item.dia,
                                    livro_id: item.livro_id,
                                    capitulo: item.capitulo,
                                    concluido: !item.concluido,
                                });
                            }
                            let estado = if item.concluido { " · concluído" } else { "" };
                            ui.label(
                                egui::RichText::new(format!(
                                    "{} {}{}",
                                    item.livro_nome, item.capitulo, estado
                                ))
                                .size(13.0)
                                .color(p.ink),
                            );
                            if ui.button("Ler").clicked() {
                                acao = Some(Acao::Ler(item.livro_id, item.capitulo));
                            }
                        });
                        ui.add_space(2.0);
                    }
                }
                Some(_) => {
                    ui.label(
                        egui::RichText::new("Nenhum capítulo neste dia.")
                            .size(13.0)
                            .color(p.ink_soft),
                    );
                }
                None => {
                    ui.label(
                        egui::RichText::new("Não foi possível carregar este dia.")
                            .size(13.0)
                            .color(p.ink_soft),
                    );
                }
            }

            ui.add_space(12.0);
            ui.separator();
            ui.add_space(8.0);
            ui.horizontal_wrapped(|ui| {
                if ui.button("Exportar .ics").clicked() {
                    acao = Some(Acao::ExportarIcs);
                }
                if plano.inicio.is_some() {
                    let rotulo = if app.ui.plano_pausado {
                        "Retomar plano"
                    } else {
                        "Pausar plano"
                    };
                    if ui.button(rotulo).clicked() {
                        acao = Some(Acao::AlternarPausa);
                    }
                }
                let mut repetir = app.ui.plano_repetir;
                if ui.checkbox(&mut repetir, "Repetir ao concluir").changed() {
                    acao = Some(Acao::AlternarRepetir);
                }
                if app.ui.plano_pausado {
                    ui.label(egui::RichText::new("pausado").size(11.0).color(p.gold));
                }
            });

            if !plano.embutido {
                ui.add_space(10.0);
                ui.label(
                    egui::RichText::new("Editar plano")
                        .size(14.0)
                        .strong()
                        .color(p.ink),
                );
                ui.horizontal(|ui| {
                    ui.label("Nome");
                    ui.add(
                        egui::TextEdit::singleline(&mut app.ui.plano_nome_edit)
                            .desired_width(180.0),
                    );
                    if ui.button("Salvar nome").clicked() {
                        acao = Some(Acao::RenomearPlano);
                    }
                });
                ui.horizontal_wrapped(|ui| {
                    ui.label("Adicionar");
                    let nome_livro = app
                        .ui
                        .plano_novo_livro
                        .and_then(|id| livros_editor.iter().find(|(lid, _, _)| *lid == id))
                        .map(|(_, n, _)| n.as_str())
                        .unwrap_or("Livro");
                    egui::ComboBox::from_id_salt("plano-novo-livro")
                        .selected_text(nome_livro)
                        .show_ui(ui, |ui| {
                            for (id, nome, _) in &livros_editor {
                                ui.selectable_value(&mut app.ui.plano_novo_livro, Some(*id), nome);
                            }
                        });
                    let max_cap = app
                        .ui
                        .plano_novo_livro
                        .and_then(|id| livros_editor.iter().find(|(lid, _, _)| *lid == id))
                        .map(|(_, _, caps)| *caps)
                        .unwrap_or(1)
                        .max(1);
                    app.ui.plano_novo_capitulo = app.ui.plano_novo_capitulo.clamp(1, max_cap);
                    ui.add(
                        egui::DragValue::new(&mut app.ui.plano_novo_capitulo)
                            .range(1..=max_cap)
                            .prefix("cap. "),
                    );
                    ui.add(
                        egui::DragValue::new(&mut app.ui.plano_novo_dia)
                            .range(1..=(plano.total_dias.max(1) + 1))
                            .prefix("dia "),
                    );
                    if ui.button("Adicionar").clicked() {
                        acao = Some(Acao::AdicionarItem);
                    }
                });
                ui.add_space(6.0);
                egui::ScrollArea::vertical()
                    .max_height(180.0)
                    .id_salt("plano-itens-editor")
                    .show(ui, |ui| {
                        for item in &itens_editor {
                            ui.horizontal(|ui| {
                                ui.label(
                                    egui::RichText::new(format!(
                                        "Dia {} · {} {}",
                                        item.dia, item.livro_nome, item.capitulo
                                    ))
                                    .size(12.0)
                                    .color(p.ink),
                                );
                                if ui.small_button("Remover").clicked() {
                                    acao = Some(Acao::RemoverItem(
                                        item.dia,
                                        item.livro_id,
                                        item.capitulo,
                                    ));
                                }
                            });
                        }
                    });
                ui.add_space(8.0);
                ui.horizontal_wrapped(|ui| {
                    ui.label("Mesclar");
                    let nome_origem = app
                        .ui
                        .plano_mesclar_origem
                        .and_then(|id| planos.iter().find(|p| p.id == id))
                        .map(|p| p.nome.as_str())
                        .unwrap_or("plano");
                    egui::ComboBox::from_id_salt("plano-mesclar")
                        .selected_text(nome_origem)
                        .show_ui(ui, |ui| {
                            for outro in planos.iter().filter(|p| Some(p.id) != selecionado) {
                                ui.selectable_value(
                                    &mut app.ui.plano_mesclar_origem,
                                    Some(outro.id),
                                    &outro.nome,
                                );
                            }
                        });
                    if ui.button("Mesclar no plano").clicked() {
                        acao = Some(Acao::Mesclar);
                    }
                });
                ui.add_space(6.0);
                let rotulo_remover = if app.ui.plano_confirmar_remocao {
                    "Confirmar remoção"
                } else {
                    "Remover plano"
                };
                if ui.button(rotulo_remover).clicked() {
                    if app.ui.plano_confirmar_remocao {
                        acao = Some(Acao::RemoverPlano);
                    } else {
                        app.ui.plano_confirmar_remocao = true;
                    }
                }
            }
        });
    });

    ui.add_space(24.0);

    // Aplica a ação depois de liberar os empréstimos de `app`.
    match acao {
        Some(Acao::Selecionar(id)) => app.selecionar_plano(id),
        Some(Acao::Iniciar) => app.iniciar_plano_selecionado(),
        Some(Acao::Reiniciar) => {
            if confirmar_reinicio {
                app.reiniciar_plano_selecionado();
            } else {
                app.ui.plano_confirmar_reinicio = true;
            }
        }
        Some(Acao::DiaAnterior) => app.plano_dia_anterior(),
        Some(Acao::ProximoDia) => app.plano_proximo_dia(),
        Some(Acao::IrParaDia(dia)) => app.ir_para_dia_plano(dia),
        Some(Acao::VoltarDiaAtual) => app.voltar_dia_atual_plano(),
        Some(Acao::Marcar {
            dia,
            livro_id,
            capitulo,
            concluido,
        }) => app.marcar_item_plano(dia, livro_id, capitulo, concluido),
        Some(Acao::Ler(livro_id, capitulo)) => app.ir_para(livro_id, capitulo, None),
        Some(Acao::CriarPlano) => app.plano_criar_custom(),
        Some(Acao::RenomearPlano) => app.plano_renomear(),
        Some(Acao::AdicionarItem) => app.plano_adicionar_item(),
        Some(Acao::RemoverItem(dia, livro_id, capitulo)) => {
            app.plano_remover_item(dia, livro_id, capitulo)
        }
        Some(Acao::RemoverPlano) => app.plano_remover_custom(),
        Some(Acao::ExportarIcs) => app.exportar_plano_ics(),
        Some(Acao::AlternarPausa) => app.plano_alternar_pausa(),
        Some(Acao::AlternarRepetir) => app.plano_alternar_repetir(),
        Some(Acao::Mesclar) => app.plano_mesclar(),
        None => {}
    }
}
