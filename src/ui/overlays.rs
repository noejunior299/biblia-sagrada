use eframe::egui;

use crate::app::{BibliaApp, EditorAnotacao};
use crate::data::models::{Livro, Testamento};
use crate::theme::{self, Palette};

// O estado que antes vivia em `thread_local!` (#55) agora mora em `BibliaApp::ui`
// (`crate::ui::EstadoUi`). `RascunhoEditor` (versículo, anotação, título,
// conteúdo) é preservado ao fechar o editor em `EstadoUi::editor_rascunho`.

pub fn ui(ctx: &egui::Context, app: &mut BibliaApp) {
    let p = theme::palette(app.tema_efetivo());

    status(ctx, app, &p);

    // #121/#141: confirmações destrutivas têm prioridade sobre os modais.
    if app.importacao_pendente.is_some() {
        confirmar_importacao(ctx, app, &p);
    }
    if app.confirmar_fecho {
        confirmar_fecho(ctx, app, &p);
    }

    // Se o App tiver interpretado Esc como "fechar editor" enquanto a
    // confirmação de descarte estava aberta, reabre o rascunho: alterações
    // não salvas nunca desaparecem sem confirmação (#39).
    if app.editor.is_none() && app.ui.editor_confirma {
        if let Some((versiculo_id, id, titulo, conteudo)) = app.ui.editor_rascunho.clone() {
            app.editor = Some(EditorAnotacao {
                versiculo_id,
                id,
                titulo,
                conteudo,
            });
        }
    }
    if app.editor.is_none() && !app.ui.editor_confirma {
        app.ui.editor_sessao = None;
        app.ui.editor_confirma = false;
        app.ui.editor_rascunho = None;
    }
    // O App pode fechar um overlay antes desta função rodar (Esc no topo da
    // pilha). Limpar aqui garante foco automático e termo limpo ao reabrir.
    if !app.dialogo_referencia {
        app.ui.referencia_foco = true;
        app.ui.erro_referencia.clear();
    }
    if !app.seletor_livros {
        app.ui.seletor_termo.clear();
        app.ui.seletor_livro = None;
        app.ui.seletor_foco = true;
        // #178: recarregar os lidos na próxima abertura (podem ter mudado).
        app.ui.seletor_lidos_livro = None;
    }

    // Um único modal por frame. Além de evitar sobreposição de janelas,
    // garante que Esc/backdrop fechem só o overlay do topo da pilha (#39).
    if app.editor.is_some() {
        editor(ctx, app, &p);
    } else if app.dialogo_referencia {
        referencia(ctx, app, &p);
    } else if app.seletor_livros {
        seletor(ctx, app, &p);
    } else if app.sobre {
        sobre(ctx, app, &p);
    } else if app.atalhos {
        atalhos(ctx, app, &p);
    }
}

/// Confirmação de importação (#121): substitui todos os dados do usuário.
/// Um backup automático é criado antes (ver `BibliaApp::executar_importacao`).
fn confirmar_importacao(ctx: &egui::Context, app: &mut BibliaApp, p: &Palette) {
    let Some(caminho) = app.importacao_pendente.clone() else {
        return;
    };
    let mut importar = false;
    let mut cancelar = false;
    egui::Window::new("Importar dados?")
        .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
        .collapsible(false)
        .resizable(false)
        .show(ctx, |ui| {
            ui.set_max_width(420.0);
            ui.label(
                "Importar substituirá os dados atuais das seções marcadas pelos do arquivo (as desmarcadas ficam intactas):",
            );
            // #188: importação seletiva (backup prévio continua em executar_importacao).
            ui.checkbox(&mut app.ui.imp_favoritos, "Favoritos");
            ui.checkbox(&mut app.ui.imp_anotacoes, "Anotações e marcadores");
            ui.checkbox(&mut app.ui.imp_planos, "Planos de leitura");
            ui.checkbox(&mut app.ui.imp_tempo, "Tempo de leitura");
            ui.checkbox(&mut app.ui.imp_config, "Configurações");
            ui.checkbox(
                &mut app.ui.imp_historico_capitulos,
                "Histórico e capítulos lidos",
            );
            ui.label(egui::RichText::new(caminho.display().to_string()).strong());
            ui.add_space(4.0);
            ui.label("Um backup automático dos dados atuais será criado antes. Deseja continuar?");
            ui.add_space(10.0);
            ui.horizontal(|ui| {
                if ui.button("Cancelar").clicked() {
                    cancelar = true;
                }
                let tudo = app.ui.imp_favoritos
                    && app.ui.imp_anotacoes
                    && app.ui.imp_planos
                    && app.ui.imp_tempo
                    && app.ui.imp_config
                    && app.ui.imp_historico_capitulos;
                let rotulo = if tudo {
                    crate::i18n::pt::IMPORTAR_E_SUBSTITUIR
                } else {
                    crate::i18n::pt::IMPORTAR
                };
                if theme::botao_primario(ui, rotulo, p).clicked() {
                    importar = true;
                }
            });
        });
    if cancelar {
        app.importacao_pendente = None;
    }
    if importar {
        app.importacao_pendente = None;
        let opcoes = app.ui.opcoes_importacao();
        if opcoes == crate::data::models::ImportacaoOpcoes::tudo() {
            app.executar_importacao(&caminho);
        } else {
            app.executar_importacao_seletiva(&caminho, &opcoes);
        }
    }
}

/// Confirmação ao fechar com rascunho não salvo (#141).
fn confirmar_fecho(ctx: &egui::Context, app: &mut BibliaApp, _p: &Palette) {
    let mut descartar = false;
    let mut continuar = false;
    egui::Window::new("Fechar com rascunho não salvo?")
        .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
        .collapsible(false)
        .resizable(false)
        .show(ctx, |ui| {
            ui.set_max_width(380.0);
            ui.label(
                "Há alterações não salvas no editor de anotação. Fechar agora descarta o texto digitado.",
            );
            ui.add_space(10.0);
            ui.horizontal(|ui| {
                if ui.button("Continuar editando").clicked() {
                    continuar = true;
                }
                if ui.button("Descartar e sair").clicked() {
                    descartar = true;
                }
            });
        });
    if continuar {
        app.confirmar_fecho = false;
    }
    if descartar {
        app.confirmar_fecho = false;
        app.fecho_confirmado = true;
        ctx.send_viewport_cmd(egui::ViewportCommand::Close);
    }
}

fn moldura(p: &Palette) -> egui::Frame {
    egui::Frame {
        inner_margin: egui::Margin::symmetric(20, 16),
        fill: p.surface,
        stroke: egui::Stroke::new(1.0_f32, p.rule),
        ..Default::default()
    }
}

/// Linha discreta no topo; desaparece sozinha depois de ~2,5 s.
fn status(ctx: &egui::Context, app: &mut BibliaApp, p: &Palette) {
    let limite = std::time::Duration::from_millis(2500);
    let expirado = app
        .status
        .as_ref()
        .map(|(_, instante)| instante.elapsed() >= limite)
        .unwrap_or(false);
    if expirado {
        app.status = None;
    }
    let mensagem = app.status.as_ref().map(|(m, _)| m.clone());
    if let Some(mensagem) = mensagem {
        egui::Window::new("status")
            .anchor(egui::Align2::CENTER_TOP, egui::vec2(0.0, 10.0))
            .title_bar(false)
            .resizable(false)
            .collapsible(false)
            .fade_in(false)
            .frame(egui::Frame {
                inner_margin: egui::Margin::symmetric(16, 9),
                fill: p.surface,
                stroke: egui::Stroke::new(1.0_f32, p.rule),
                ..Default::default()
            })
            .show(ctx, |ui| {
                let resp = ui.label(egui::RichText::new(&mensagem).size(13.0).color(p.ink));
                // WCAG 4.1.2/4.1.3: rótulo acessível + live region (`announce`).
                crate::a11y::widget_info(&resp, egui::Role::Label, mensagem.clone(), true);
                resp.ctx.accesskit_node_builder(resp.id, |node| {
                    node.set_role(egui::accesskit::Role::Status);
                    node.set_live(egui::accesskit::Live::Polite);
                });
                // anúncio para tecnologia assistiva (não só status visual).
                crate::a11y::announce(ctx, &mensagem);
            });
    }
}

fn seletor(ctx: &egui::Context, app: &mut BibliaApp, p: &Palette) {
    let livros: Vec<Livro> = app.livros.clone();
    let mut fecha = false;
    let mut abrir: Option<(i64, i32)> = None;

    let resposta = egui::containers::Modal::new(egui::Id::unique("seletor-livros"))
        .frame(moldura(p))
        .show(ctx, |ui| {
            ui.set_min_width(560.0);
            ui.label(
                egui::RichText::new("Escolher livro")
                    .size(19.0)
                    .strong()
                    .color(p.ink),
            );
            ui.add_space(10.0);

            // As teclas são consumidas antes do TextEdit, senão as setas só
            // moveriam o cursor e o Tab mudaria de widget (#25).
            let (mut acima, mut abaixo, mut confirmar) = (false, false, false);
            ui.input_mut(|input| {
                acima = input.consume_key(egui::Modifiers::NONE, egui::Key::ArrowUp)
                    || input.consume_key(egui::Modifiers::SHIFT, egui::Key::Tab);
                abaixo = input.consume_key(egui::Modifiers::NONE, egui::Key::ArrowDown)
                    || input.consume_key(egui::Modifiers::NONE, egui::Key::Tab);
                confirmar = input.consume_key(egui::Modifiers::NONE, egui::Key::Enter);
            });

            let pedir_foco = app.ui.seletor_foco;
            let mut termo = app.ui.seletor_termo.clone();
            let campo = ui.add_sized(
                [520.0, 34.0],
                egui::TextEdit::singleline(&mut termo)
                    .hint_text(egui::RichText::new("Nome do livro").color(p.ink_soft))
                    .background_color(p.surface),
            );
            if pedir_foco {
                campo.request_focus();
            }
            app.ui.seletor_foco = false;
            app.ui.seletor_termo = termo.clone();

            ui.label(
                egui::RichText::new("Use as setas ou Tab para navegar. Enter seleciona o livro.")
                    .size(12.0)
                    .color(p.ink_soft),
            );
            ui.add_space(8.0);

            // `normalizar` remove acentos: "exodo" encontra "Êxodo",
            // "cantico" encontra "Cântico" e "1jo" encontra "1Jo".
            let agulha = crate::util::normalizar(termo.trim());
            let filtrados: Vec<Livro> = livros
                .iter()
                .filter(|l| {
                    agulha.is_empty()
                        || crate::util::normalizar(&l.nome).contains(agulha.as_str())
                        || crate::util::normalizar(&l.abreviacao).contains(agulha.as_str())
                })
                .cloned()
                .collect();

            let atual = app
                .ui
                .seletor_livro
                .filter(|id| filtrados.iter().any(|l| l.id == *id));
            let indice = atual.and_then(|id| filtrados.iter().position(|l| l.id == id));
            let mut selecionado = atual;
            if !filtrados.is_empty() {
                if abaixo {
                    let proximo = indice.map_or(0, |i| (i + 1) % filtrados.len());
                    selecionado = filtrados.get(proximo).map(|l| l.id);
                } else if acima {
                    let anterior = match indice {
                        Some(0) => filtrados.len() - 1,
                        Some(i) => i - 1,
                        None => filtrados.len() - 1,
                    };
                    selecionado = filtrados.get(anterior).map(|l| l.id);
                }
            }

            let mut escolhido: Option<i64> = None;
            ui.columns(2, |colunas| {
                let (esquerda, direita) = colunas.split_at_mut(1);
                coluna(
                    &mut esquerda[0],
                    &filtrados,
                    Testamento::Antigo,
                    "Antigo Testamento",
                    selecionado,
                    &mut escolhido,
                    p,
                );
                coluna(
                    &mut direita[0],
                    &filtrados,
                    Testamento::Novo,
                    "Novo Testamento",
                    selecionado,
                    &mut escolhido,
                    p,
                );
            });
            if let Some(id) = escolhido {
                selecionado = Some(id);
            }
            app.ui.seletor_livro = selecionado;

            if confirmar {
                match selecionado {
                    // Já com um livro selecionado, Enter abre o capítulo 1;
                    // na primeira tecla ele apenas escolhe o resultado.
                    Some(id) if Some(id) == atual => abrir = Some((id, 1)),
                    Some(_) => {}
                    None => {
                        if let Some(l) = filtrados.first() {
                            app.ui.seletor_livro = Some(l.id);
                        }
                    }
                }
            }

            ui.add_space(14.0);
            ui.separator();
            ui.add_space(10.0);
            let alvo = app
                .ui
                .seletor_livro
                .and_then(|id| livros.iter().find(|l| l.id == id));
            match alvo {
                Some(l) => {
                    let id = l.id;
                    let total = l.capitulos_total;
                    ui.label(
                        egui::RichText::new(format!("Capítulos de {}", l.nome))
                            .size(12.0)
                            .color(p.ink_soft),
                    );
                    // #178: progresso do livro — capítulos lidos (✓) e %.
                    if app.ui.seletor_lidos_livro != Some(id) {
                        match app.db.capitulos_lidos_do_livro(id) {
                            Ok(lidos) => app.ui.seletor_lidos = lidos,
                            Err(_) => app.ui.seletor_lidos.clear(),
                        }
                        app.ui.seletor_lidos_livro = Some(id);
                    }
                    let lidos = app.ui.seletor_lidos.clone();
                    let lidos_no_livro = lidos.iter().filter(|c| **c >= 1 && **c <= total).count();
                    let percentual = if total > 0 {
                        lidos_no_livro as f32 * 100.0 / total as f32
                    } else {
                        0.0
                    };
                    ui.label(
                        egui::RichText::new(format!(
                            "{} de {} capítulos lidos ({percentual:.0}%)",
                            lidos_no_livro, total
                        ))
                        .size(12.0)
                        .strong()
                        .color(p.ink),
                    );
                    let mut ir: Option<i32> = None;
                    egui::ScrollArea::vertical()
                        .max_height(190.0)
                        .show(ui, |ui| {
                            ui.horizontal_wrapped(|ui| {
                                for c in 1..=total {
                                    // ✓ marca capítulo lido (#178); alvo ≥44px (#189).
                                    let texto = if lidos.contains(&c) {
                                        format!("✓{c}")
                                    } else {
                                        c.to_string()
                                    };
                                    let rotulo = egui::RichText::new(texto).color(p.ink);
                                    if ui
                                        .add_sized(
                                            [theme::ALVO_MINIMO, theme::ALVO_MINIMO],
                                            egui::Button::new(rotulo),
                                        )
                                        .clicked()
                                    {
                                        ir = Some(c);
                                    }
                                }
                            });
                        });
                    if let Some(c) = ir {
                        abrir = Some((id, c));
                    }
                }
                None => {
                    ui.label(
                        egui::RichText::new("Escolha um livro para ver os capítulos.")
                            .size(13.0)
                            .color(p.ink_soft),
                    );
                }
            }

            ui.add_space(10.0);
            if ui.button(crate::i18n::pt::FECHAR).clicked() {
                fecha = true;
            }
        });

    if let Some((id, cap)) = abrir {
        app.ir_para(id, cap, None);
        app.seletor_livros = false;
    }
    if resposta.should_close() || fecha || !app.seletor_livros {
        app.seletor_livros = false;
        app.ui.seletor_termo.clear();
        app.ui.seletor_livro = None;
        app.ui.seletor_foco = true;
    }
}

fn coluna(
    ui: &mut egui::Ui,
    livros: &[Livro],
    testamento: Testamento,
    titulo: &str,
    selecionado: Option<i64>,
    escolhido: &mut Option<i64>,
    p: &Palette,
) {
    ui.label(
        egui::RichText::new(titulo)
            .size(13.0)
            .strong()
            .color(p.gold),
    );
    ui.separator();
    egui::ScrollArea::vertical()
        .max_height(320.0)
        .show(ui, |ui| {
            for l in livros.iter().filter(|l| l.testamento == testamento) {
                let ativo = selecionado == Some(l.id);
                let botao = egui::Button::new(egui::RichText::new(&l.nome).color(if ativo {
                    p.gold
                } else {
                    p.ink
                }))
                .fill(if ativo { p.gold_wash } else { p.surface })
                .min_size(egui::vec2(theme::ALVO_MINIMO, theme::ALVO_MINIMO));
                if ui.add(botao).clicked() {
                    *escolhido = Some(l.id);
                }
            }
        });
}

fn editor(ctx: &egui::Context, app: &mut BibliaApp, p: &Palette) {
    // Clona a entrada para não segurar empréstimo de `app.editor` dentro do modal.
    let Some(atual) = app.editor.clone() else {
        app.ui.editor_sessao = None;
        app.ui.editor_original = (String::new(), String::new());
        app.ui.editor_rascunho = None;
        app.ui.editor_confirma = false;
        return;
    };

    let versiculo_id = atual.versiculo_id;
    let id_anotacao = atual.id;
    let titulo_inicial = atual.titulo;
    let conteudo_inicial = atual.conteudo;
    let sessao = (versiculo_id, id_anotacao);
    let novo = app.ui.editor_sessao != Some(sessao);
    if novo {
        app.ui.editor_sessao = Some(sessao);
        app.ui.editor_original = (titulo_inicial.clone(), conteudo_inicial.clone());
        app.ui.editor_confirma = false;
    }

    let referencia = referencia_do_versiculo(app, versiculo_id);
    let erro = app.ui.erro_editor.clone();
    let original = app.ui.editor_original.clone();
    let mut titulo = titulo_inicial;
    let mut conteudo = conteudo_inicial;
    let sujo = titulo != original.0 || conteudo != original.1;
    let confirma = app.ui.editor_confirma;
    let mut salvar = false;
    let mut cancelar = false;
    let mut fechar = false;

    // Mantém os rascunhos no estado para sobreviver a um Esc global.
    app.ui.editor_rascunho = Some((versiculo_id, id_anotacao, titulo.clone(), conteudo.clone()));

    let resposta = egui::containers::Modal::new(egui::Id::unique("editor-anotacao"))
        .frame(moldura(p))
        .show(ctx, |ui| {
            ui.set_min_width(470.0);
            ui.label(
                egui::RichText::new("Anotação")
                    .size(19.0)
                    .strong()
                    .color(p.ink),
            );
            ui.label(egui::RichText::new(&referencia).size(12.0).color(p.gold));
            ui.add_space(12.0);

            ui.label(egui::RichText::new("Título").size(12.0).color(p.ink_soft));
            let campo = ui.add_sized(
                [450.0, 32.0],
                egui::TextEdit::singleline(&mut titulo)
                    .hint_text(egui::RichText::new("Um título breve").color(p.ink_soft))
                    .background_color(p.surface),
            );
            if novo {
                campo.request_focus();
            }
            ui.add_space(10.0);
            ui.label(egui::RichText::new("Conteúdo").size(12.0).color(p.ink_soft));
            ui.add_sized(
                [450.0, 170.0],
                egui::TextEdit::multiline(&mut conteudo)
                    .hint_text(
                        egui::RichText::new("Escreva sua reflexão sobre este versículo...")
                            .color(p.ink_soft),
                    )
                    .background_color(p.surface),
            );

            if !erro.is_empty() {
                ui.add_space(6.0);
                ui.label(egui::RichText::new(&erro).size(12.0).color(p.wine));
            }

            if confirma {
                ui.add_space(12.0);
                ui.separator();
                ui.add_space(10.0);
                ui.label(
                    egui::RichText::new("Esta anotação tem alterações não salvas.")
                        .size(13.0)
                        .color(p.ink),
                );
                ui.horizontal(|ui| {
                    if ui.button("Continuar editando").clicked() {
                        app.ui.editor_confirma = false;
                    }
                    if ui.button("Descartar alterações").clicked() {
                        cancelar = true;
                    }
                });
            } else {
                ui.add_space(14.0);
                ui.horizontal(|ui| {
                    if ui.button("Salvar anotação").clicked() {
                        if titulo.trim().is_empty() || conteudo.trim().is_empty() {
                            app.ui.erro_editor =
                                "Dê um título e escreva o conteúdo antes de salvar.".to_string();
                        } else {
                            salvar = true;
                        }
                    }
                    if ui.button("Cancelar").clicked() {
                        fechar = true;
                    }
                });
            }
        });

    if resposta.should_close() {
        fechar = true;
    }
    if fechar {
        if sujo {
            // Esc/backdrop/Cancelar só pedem a decisão; nada é descartado
            // enquanto o usuário não confirmar.
            app.ui.editor_confirma = true;
        } else {
            cancelar = true;
        }
    }
    if cancelar {
        app.editor = None;
        limpar_editor(&mut app.ui);
        return;
    }
    if let Some(e) = app.editor.as_mut() {
        e.titulo = titulo;
        e.conteudo = conteudo;
    }
    if salvar {
        app.salvar_anotacao();
        limpar_editor(&mut app.ui);
    }
}

fn limpar_editor(ui: &mut crate::ui::EstadoUi) {
    ui.erro_editor.clear();
    ui.editor_sessao = None;
    ui.editor_original = (String::new(), String::new());
    ui.editor_rascunho = None;
    ui.editor_confirma = false;
}

fn referencia_do_versiculo(app: &BibliaApp, id: i64) -> String {
    match app.versiculos.iter().find(|v| v.id == id) {
        Some(v) => {
            let abreviacao = app
                .livros
                .iter()
                .find(|l| l.id == v.livro_id)
                .map(|l| l.abreviacao.clone())
                // Sem `unwrap_or_default()`; livro ausente vira "Bíblia".
                .unwrap_or_else(|| "Bíblia".to_owned());
            crate::util::referencia(&abreviacao, v.capitulo, v.numero)
        }
        None => "Versículo selecionado".to_string(),
    }
}

/// "Ir para referência" (#44): campo pequeno ligado a `referencia_termo`.
fn referencia(ctx: &egui::Context, app: &mut BibliaApp, p: &Palette) {
    let pedir_foco = app.ui.referencia_foco;
    app.ui.referencia_foco = false;
    let erro = app.ui.erro_referencia.clone();
    let mut cancelar = false;
    let mut abrir = false;

    let resposta = egui::containers::Modal::new(egui::Id::unique("ir-referencia"))
        .frame(moldura(p))
        .show(ctx, |ui| {
            ui.set_min_width(400.0);
            ui.label(
                egui::RichText::new("Ir para referência")
                    .size(19.0)
                    .strong()
                    .color(p.ink),
            );
            ui.label(
                egui::RichText::new("Exemplo: Gn 1, Mt 15,3 ou Jo 3:16")
                    .size(12.0)
                    .color(p.ink_soft),
            );
            ui.add_space(10.0);

            let mut entrar = false;
            ui.input_mut(|input| {
                entrar = input.consume_key(egui::Modifiers::NONE, egui::Key::Enter);
            });
            let campo = ui.add_sized(
                [380.0, 34.0],
                egui::TextEdit::singleline(&mut app.referencia_termo)
                    .hint_text(egui::RichText::new("Livro, capítulo e versículo").color(p.ink_soft))
                    .background_color(p.surface),
            );
            if pedir_foco {
                campo.request_focus();
            }
            if !erro.is_empty() {
                ui.add_space(6.0);
                ui.label(egui::RichText::new(&erro).size(12.0).color(p.wine));
            }

            ui.add_space(12.0);
            ui.horizontal(|ui| {
                if ui.button("Abrir referência").clicked() {
                    abrir = true;
                }
                if ui.button("Cancelar").clicked() {
                    cancelar = true;
                }
            });
            if entrar {
                abrir = true;
            }
        });

    if resposta.should_close() {
        cancelar = true;
    }
    if abrir {
        let termo = app.referencia_termo.clone();
        if app.abrir_referencia(&termo) {
            app.ui.erro_referencia.clear();
            app.dialogo_referencia = false;
            app.ui.referencia_foco = true;
        } else {
            app.ui.erro_referencia =
                "Não encontramos essa referência. Tente um livro e um capítulo.".to_string();
        }
    }
    if cancelar {
        app.dialogo_referencia = false;
        app.ui.erro_referencia.clear();
        app.ui.referencia_foco = true;
    }
}

/// Textura do avatar do criador, carregada uma vez e cacheada no contexto.
fn textura_avatar(ctx: &egui::Context) -> Option<egui::TextureHandle> {
    let id = egui::Id::unique("sobre-avatar-noejunior299");
    if let Some(textura) = ctx.data(|d| d.get_temp::<egui::TextureHandle>(id)) {
        return Some(textura);
    }
    // Embutida no binário: o Sobre funciona offline.
    let bytes = include_bytes!("../../assets/avatar-noejunior299.png");
    let img = image::load_from_memory(bytes).ok()?.to_rgba8();
    let tamanho = [img.width() as usize, img.height() as usize];
    let color = egui::ColorImage::from_rgba_unmultiplied(tamanho, img.as_raw());
    let textura = ctx.load_texture("sobre-avatar", color, egui::TextureOptions::LINEAR);
    ctx.data_mut(|d| d.insert_temp(id, textura.clone()));
    Some(textura)
}

fn sobre(ctx: &egui::Context, app: &mut BibliaApp, p: &Palette) {
    // #53: `estatisticas` não é `unwrap_or_default()`. Falha vira aviso;
    // não mostramos zeros como se não houvesse dados.
    let (stats, stats_erro) = match app.dados_em_cache("estatisticas", |db| db.estatisticas()) {
        Ok(stats) => (stats, None),
        Err(erro) => (
            crate::data::models::Estatisticas::default(),
            Some(erro.to_string()),
        ),
    };
    let ultimo = stats
        .ultimo_acesso
        .as_deref()
        .map(crate::util::data_relativa)
        .unwrap_or_else(|| "ainda sem leitura".to_string());

    let resposta = egui::containers::Modal::new(egui::Id::unique("sobre"))
        .frame(moldura(p))
        .show(ctx, |ui| {
            ui.set_min_width(400.0);
            ui.label(
                egui::RichText::new("Bíblia Sagrada")
                    .size(19.0)
                    .strong()
                    .color(p.ink),
            );
            ui.label(
                egui::RichText::new(format!("Versão {}", env!("CARGO_PKG_VERSION")))
                    .size(12.0)
                    .color(p.ink_soft),
            );
            ui.label(
                egui::RichText::new("King James em Português (KJA)")
                    .size(12.0)
                    .color(p.gold),
            );
            ui.add_space(12.0);
            ui.separator();
            ui.add_space(10.0);
            ui.label(
                egui::RichText::new("A leitura acontece aqui, mesmo sem conexão.")
                    .size(13.0)
                    .color(p.ink),
            );
            ui.label(
                egui::RichText::new("Seus favoritos e anotações ficam neste computador.")
                    .size(12.0)
                    .color(p.ink_soft),
            );
            ui.add_space(12.0);
            ui.separator();
            ui.add_space(10.0);
            ui.label(
                egui::RichText::new("Seu caderno")
                    .size(13.0)
                    .strong()
                    .color(p.ink),
            );
            // #53: falha de `estatisticas` é exibida, não zerada silenciosamente.
            if let Some(msg) = &stats_erro {
                theme::aviso_erro(ui, &format!("Estatísticas indisponíveis: {msg}"));
            }
            theme::linha(
                ui,
                "Favoritos guardados",
                &stats.total_favoritos.to_string(),
                p,
            );
            theme::linha(
                ui,
                "Anotações escritas",
                &stats.total_anotacoes.to_string(),
                p,
            );
            theme::linha(
                ui,
                "Capítulos visitados",
                &stats.capitulos_visitados.to_string(),
                p,
            );
            theme::linha(ui, "Última leitura", &ultimo, p);
            ui.add_space(12.0);
            ui.separator();
            ui.add_space(10.0);

            // Criador: foto, nome, canais e convite a contribuir.
            ui.horizontal(|ui| {
                if let Some(textura) = textura_avatar(ctx) {
                    ui.add(
                        egui::Image::new(&textura)
                            .fit_to_exact_size(egui::vec2(56.0, 56.0))
                            .corner_radius(egui::CornerRadius::same(28)),
                    );
                    ui.add_space(10.0);
                }
                ui.vertical(|ui| {
                    ui.label(
                        egui::RichText::new("Noé Júnior Dombaxi Idagi")
                            .size(14.0)
                            .strong()
                            .color(p.ink),
                    );
                    ui.label(
                        egui::RichText::new("Criador do aplicativo")
                            .size(12.0)
                            .color(p.ink_soft),
                    );
                    ui.label(
                        egui::RichText::new("Aberto a qualquer dúvida.")
                            .size(12.0)
                            .color(p.ink_soft),
                    );
                });
            });
            ui.add_space(8.0);
            ui.hyperlink_to(
                "LinkedIn · noejunior299",
                "https://www.linkedin.com/in/noejunior299/",
            );
            ui.hyperlink_to(
                "GitHub · noejunior299/biblia-sagrada",
                "https://github.com/noejunior299/biblia-sagrada",
            );
            ui.add_space(6.0);
            ui.label(
                egui::RichText::new(
                    "Código aberto (open source) sob licença MIT: qualquer pessoa pode contribuir.\nFontes sob licença OFL.",
                )
                .size(12.0)
                .color(p.ink_soft),
            );
        });
    if resposta.should_close() {
        app.sobre = false;
    }
}

fn atalhos(ctx: &egui::Context, app: &mut BibliaApp, p: &Palette) {
    let resposta = egui::containers::Modal::new(egui::Id::unique("atalhos"))
        .frame(moldura(p))
        .show(ctx, |ui| {
            ui.set_min_width(380.0);
            ui.label(
                egui::RichText::new(crate::i18n::pt::ATALHOS_TITULO)
                    .size(19.0)
                    .strong()
                    .color(p.ink),
            );
            ui.add_space(10.0);
            // Textos conferidos com os atalhos implementados no App (#21).
            for (atalho, acao) in [
                ("Ctrl + K", "Buscar, com o campo já em foco"),
                ("Ctrl + F", "Ir para a busca"),
                ("Ctrl + G", "Ir para referência"),
                ("Ctrl + B", "Ir para a Bíblia"),
                ("Ctrl + D", "Ir para Favoritos"),
                ("Ctrl + Home", "Ir para o Início"),
                ("Ctrl + ,", "Configurações"),
                ("Ctrl + Q", "Sair do aplicativo"),
                ("Ctrl + N", "Nova anotação no versículo selecionado"),
                ("Ctrl + Shift + A", "Ir para Anotações"),
                ("Ctrl + = / Ctrl + -", "Aumentar ou reduzir o texto"),
                ("Ctrl + 0", "Restaurar o tamanho do texto"),
                ("Ctrl + Shift + T", "Alternar tema"),
                ("Tab / Shift + Tab", "Navegar entre controles e versículos"),
                (
                    "Enter / Espaço",
                    "Acionar controle focado / selecionar versículo",
                ),
                ("Setas esquerda/direita", "Capítulo anterior ou seguinte"),
                (
                    "Setas acima/abaixo",
                    crate::i18n::pt::ATALHO_SETAS_VERSICULO,
                ),
                ("F / N", "Favoritar ou anotar o versículo"),
                ("F11", "Tela inteira"),
                ("Esc", "Fechar a janela aberta"),
            ] {
                ui.horizontal(|ui| {
                    ui.label(
                        egui::RichText::new(atalho)
                            .size(12.0)
                            .strong()
                            .color(p.gold),
                    );
                    ui.label(egui::RichText::new(acao).size(13.0).color(p.ink));
                });
            }
        });
    if resposta.should_close() {
        app.atalhos = false;
    }
}
