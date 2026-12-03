use eframe::egui;

use crate::app::{BibliaApp, EditorAnotacao};
use crate::data::models::{Livro, Testamento};
use crate::theme::{self, Palette};

// (versículo, anotação, título, conteúdo) — rascunho preservado ao fechar o editor.
type RascunhoEditor = (i64, Option<i64>, String, String);

thread_local! {
    static SELETOR_TERMO: std::cell::RefCell<String> = const { std::cell::RefCell::new(String::new()) };
    static SELETOR_LIVRO: std::cell::Cell<Option<i64>> = const { std::cell::Cell::new(None) };
    static SELETOR_FOCO: std::cell::Cell<bool> = const { std::cell::Cell::new(true) };
    static ERRO_EDITOR: std::cell::RefCell<String> = const { std::cell::RefCell::new(String::new()) };
    // Identidade da sessão do editor: ao abrir uma anotação diferente, o
    // título volta a receber o foco e a linha de base das alterações muda.
    static EDITOR_SESSAO: std::cell::Cell<Option<(i64, Option<i64>)>> = const { std::cell::Cell::new(None) };
    static EDITOR_ORIGINAL: std::cell::RefCell<(String, String)> = const {
        std::cell::RefCell::new((String::new(), String::new()))
    };
    static EDITOR_RASCUNHO: std::cell::RefCell<Option<RascunhoEditor>> = const {
        std::cell::RefCell::new(None)
    };
    static EDITOR_CONFIRMA: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    static REFERENCIA_FOCO: std::cell::Cell<bool> = const { std::cell::Cell::new(true) };
    static ERRO_REFERENCIA: std::cell::RefCell<String> = const { std::cell::RefCell::new(String::new()) };
}

pub fn ui(ctx: &egui::Context, app: &mut BibliaApp) {
    let p = theme::palette(app.tema_efetivo());

    status(ctx, app, &p);

    // Se o App tiver interpretado Esc como "fechar editor" enquanto a
    // confirmação de descarte estava aberta, reabre o rascunho: alterações
    // não salvas nunca desaparecem sem confirmação (#39).
    if app.editor.is_none() && EDITOR_CONFIRMA.get() {
        EDITOR_RASCUNHO.with(|r| {
            if let Some((versiculo_id, id, titulo, conteudo)) = r.borrow().clone() {
                app.editor = Some(EditorAnotacao {
                    versiculo_id,
                    id,
                    titulo,
                    conteudo,
                });
            }
        });
    }
    if app.editor.is_none() && !EDITOR_CONFIRMA.get() {
        EDITOR_SESSAO.set(None);
        EDITOR_CONFIRMA.set(false);
        EDITOR_RASCUNHO.with(|r| *r.borrow_mut() = None);
    }
    // O App pode fechar um overlay antes desta função rodar (Esc no topo da
    // pilha). Limpar aqui garante foco automático e termo limpo ao reabrir.
    if !app.dialogo_referencia {
        REFERENCIA_FOCO.set(true);
        ERRO_REFERENCIA.with(|e| e.borrow_mut().clear());
    }
    if !app.seletor_livros {
        SELETOR_TERMO.with(|t| t.borrow_mut().clear());
        SELETOR_LIVRO.set(None);
        SELETOR_FOCO.set(true);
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
                crate::a11y::widget_info(&resp, egui::WidgetType::Label, mensagem.clone(), true);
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

    let resposta = egui::containers::Modal::new(egui::Id::new("seletor-livros"))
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

            let pedir_foco = SELETOR_FOCO.get();
            let mut termo = SELETOR_TERMO.with(|t| t.borrow().clone());
            let campo = ui.add_sized(
                [520.0, 34.0],
                egui::TextEdit::singleline(&mut termo)
                    .hint_text(egui::RichText::new("Nome do livro").color(p.ink_soft))
                    .background_color(p.surface),
            );
            if pedir_foco {
                campo.request_focus();
            }
            SELETOR_FOCO.set(false);
            SELETOR_TERMO.with(|t| *t.borrow_mut() = termo.clone());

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

            let atual = SELETOR_LIVRO
                .get()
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
            SELETOR_LIVRO.set(selecionado);

            if confirmar {
                match selecionado {
                    // Já com um livro selecionado, Enter abre o capítulo 1;
                    // na primeira tecla ele apenas escolhe o resultado.
                    Some(id) if Some(id) == atual => abrir = Some((id, 1)),
                    Some(_) => {}
                    None => {
                        if let Some(l) = filtrados.first() {
                            SELETOR_LIVRO.set(Some(l.id));
                        }
                    }
                }
            }

            ui.add_space(14.0);
            ui.separator();
            ui.add_space(10.0);
            let alvo = SELETOR_LIVRO
                .get()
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
                    let mut ir: Option<i32> = None;
                    egui::ScrollArea::vertical()
                        .max_height(190.0)
                        .show(ui, |ui| {
                            ui.horizontal_wrapped(|ui| {
                                for c in 1..=total {
                                    let rotulo = egui::RichText::new(c.to_string()).color(p.ink);
                                    if ui
                                        .add_sized(
                                            [38.0, theme::ALVO_MINIMO],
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
            if ui.button("Fechar").clicked() {
                fecha = true;
            }
        });

    if let Some((id, cap)) = abrir {
        app.ir_para(id, cap, None);
        app.seletor_livros = false;
    }
    if resposta.should_close() || fecha || !app.seletor_livros {
        app.seletor_livros = false;
        SELETOR_TERMO.with(|t| t.borrow_mut().clear());
        SELETOR_LIVRO.set(None);
        SELETOR_FOCO.set(true);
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
    let Some(atual) = app.editor.as_ref() else {
        EDITOR_SESSAO.set(None);
        EDITOR_ORIGINAL.with(|o| *o.borrow_mut() = (String::new(), String::new()));
        EDITOR_RASCUNHO.with(|r| *r.borrow_mut() = None);
        EDITOR_CONFIRMA.set(false);
        return;
    };

    let versiculo_id = atual.versiculo_id;
    let id_anotacao = atual.id;
    let titulo_inicial = atual.titulo.clone();
    let conteudo_inicial = atual.conteudo.clone();
    let sessao = (versiculo_id, id_anotacao);
    let novo = EDITOR_SESSAO.get() != Some(sessao);
    if novo {
        EDITOR_SESSAO.set(Some(sessao));
        EDITOR_ORIGINAL.with(|o| {
            *o.borrow_mut() = (titulo_inicial.clone(), conteudo_inicial.clone());
        });
        EDITOR_CONFIRMA.set(false);
    }

    let referencia = referencia_do_versiculo(app, versiculo_id);
    let erro = ERRO_EDITOR.with(|e| e.borrow().clone());
    let original = EDITOR_ORIGINAL.with(|o| o.borrow().clone());
    let mut titulo = titulo_inicial;
    let mut conteudo = conteudo_inicial;
    let sujo = titulo != original.0 || conteudo != original.1;
    let confirma = EDITOR_CONFIRMA.get();
    let mut salvar = false;
    let mut cancelar = false;
    let mut fechar = false;

    // Mantém os rascunhos fora do app para sobreviver a um Esc global.
    EDITOR_RASCUNHO.with(|r| {
        *r.borrow_mut() = Some((versiculo_id, id_anotacao, titulo.clone(), conteudo.clone()));
    });

    let resposta = egui::containers::Modal::new(egui::Id::new("editor-anotacao"))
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
                        EDITOR_CONFIRMA.set(false);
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
                            ERRO_EDITOR.with(|e| {
                                *e.borrow_mut() =
                                    "Dê um título e escreva o conteúdo antes de salvar."
                                        .to_string();
                            });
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
            EDITOR_CONFIRMA.set(true);
        } else {
            cancelar = true;
        }
    }
    if cancelar {
        app.editor = None;
        limpar_editor();
        return;
    }
    if let Some(e) = app.editor.as_mut() {
        e.titulo = titulo;
        e.conteudo = conteudo;
    }
    if salvar {
        app.salvar_anotacao();
        limpar_editor();
    }
}

fn limpar_editor() {
    ERRO_EDITOR.with(|e| e.borrow_mut().clear());
    EDITOR_SESSAO.set(None);
    EDITOR_ORIGINAL.with(|o| *o.borrow_mut() = (String::new(), String::new()));
    EDITOR_RASCUNHO.with(|r| *r.borrow_mut() = None);
    EDITOR_CONFIRMA.set(false);
}

fn referencia_do_versiculo(app: &BibliaApp, id: i64) -> String {
    match app.versiculos.iter().find(|v| v.id == id) {
        Some(v) => {
            let abreviacao = app
                .livros
                .iter()
                .find(|l| l.id == v.livro_id)
                .map(|l| l.abreviacao.clone())
                .unwrap_or_default();
            crate::util::referencia(&abreviacao, v.capitulo, v.numero)
        }
        None => "Versículo selecionado".to_string(),
    }
}

/// "Ir para referência" (#44): campo pequeno ligado a `referencia_termo`.
fn referencia(ctx: &egui::Context, app: &mut BibliaApp, p: &Palette) {
    let pedir_foco = REFERENCIA_FOCO.get();
    REFERENCIA_FOCO.set(false);
    let erro = ERRO_REFERENCIA.with(|e| e.borrow().clone());
    let mut cancelar = false;
    let mut abrir = false;

    let resposta = egui::containers::Modal::new(egui::Id::new("ir-referencia"))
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
            ERRO_REFERENCIA.with(|e| e.borrow_mut().clear());
            app.dialogo_referencia = false;
            REFERENCIA_FOCO.set(true);
        } else {
            ERRO_REFERENCIA.with(|e| {
                *e.borrow_mut() =
                    "Não encontramos essa referência. Tente um livro e um capítulo.".to_string();
            });
        }
    }
    if cancelar {
        app.dialogo_referencia = false;
        ERRO_REFERENCIA.with(|e| e.borrow_mut().clear());
        REFERENCIA_FOCO.set(true);
    }
}

fn sobre(ctx: &egui::Context, app: &mut BibliaApp, p: &Palette) {
    let stats = app.db.estatisticas().unwrap_or_default();
    let ultimo = stats
        .ultimo_acesso
        .as_deref()
        .map(crate::util::data_relativa)
        .unwrap_or_else(|| "ainda sem leitura".to_string());

    let resposta = egui::containers::Modal::new(egui::Id::new("sobre"))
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
            ui.label(
                egui::RichText::new("Código sob licença MIT. Fontes sob licença OFL.")
                    .size(12.0)
                    .color(p.ink_soft),
            );
        });
    if resposta.should_close() {
        app.sobre = false;
    }
}

fn atalhos(ctx: &egui::Context, app: &mut BibliaApp, p: &Palette) {
    let resposta = egui::containers::Modal::new(egui::Id::new("atalhos"))
        .frame(moldura(p))
        .show(ctx, |ui| {
            ui.set_min_width(380.0);
            ui.label(
                egui::RichText::new("Atalhos de teclado")
                    .size(19.0)
                    .strong()
                    .color(p.ink),
            );
            ui.add_space(10.0);
            // Textos conferidos com os atalhos implementados no App (#21).
            for (atalho, acao) in [
                ("Ctrl + K", "Buscar, com o campo já em foco"),
                ("Ctrl + G", "Ir para referência"),
                ("Ctrl + ,", "Configurações"),
                ("Ctrl + = / Ctrl + -", "Aumentar ou reduzir o texto"),
                ("Ctrl + 0", "Restaurar o tamanho do texto"),
                ("Ctrl + Shift + T", "Alternar tema"),
                ("Tab / Shift + Tab", "Navegar entre controles e versículos"),
                (
                    "Enter / Espaço",
                    "Acionar controle focado / selecionar versículo",
                ),
                ("Setas esquerda/direita", "Capítulo anterior ou seguinte"),
                ("Setas acima/abaixo", "Versículo anterior ou seguinte"),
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
