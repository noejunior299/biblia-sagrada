use eframe::egui;

use crate::app::BibliaApp;
use crate::data::models::{Livro, Testamento};
use crate::theme::{self, Palette};

thread_local! {
    static SELETOR_TERMO: std::cell::RefCell<String> = const { std::cell::RefCell::new(String::new()) };
    static SELETOR_LIVRO: std::cell::Cell<Option<i64>> = const { std::cell::Cell::new(None) };
    static SELETOR_FOCO: std::cell::Cell<bool> = const { std::cell::Cell::new(true) };
    static ERRO_EDITOR: std::cell::RefCell<String> = const { std::cell::RefCell::new(String::new()) };
}

pub fn ui(ctx: &egui::Context, app: &mut BibliaApp) {
    let p = theme::palette(app.tema);

    status(ctx, app, &p);

    if app.seletor_livros {
        seletor(ctx, app, &p);
    }
    if app.editor.is_some() {
        editor(ctx, app, &p);
    }
    if app.sobre {
        sobre(ctx, app, &p);
    }
    if app.atalhos {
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
                ui.label(egui::RichText::new(mensagem).size(13.0).color(p.ink));
            });
    }
}

fn seletor(ctx: &egui::Context, app: &mut BibliaApp, p: &Palette) {
    let livros: Vec<Livro> = app.livros.clone();
    let mut fecha = false;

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

            let pedir_foco = SELETOR_FOCO.get();
            SELETOR_TERMO.with(|t| {
                let mut termo = t.borrow_mut();
                let campo = ui.add_sized(
                    [520.0, 34.0],
                    egui::TextEdit::singleline(&mut *termo)
                        .hint_text(egui::RichText::new("Nome do livro").color(p.ink_soft))
                        .background_color(p.surface),
                );
                if pedir_foco {
                    campo.request_focus();
                }
            });
            SELETOR_FOCO.set(false);

            ui.add_space(10.0);
            let termo = SELETOR_TERMO.with(|t| t.borrow().trim().to_lowercase());
            let filtrados: Vec<Livro> = livros
                .iter()
                .filter(|l| {
                    termo.is_empty()
                        || l.nome.to_lowercase().contains(termo.as_str())
                        || l.abreviacao.to_lowercase().contains(termo.as_str())
                })
                .cloned()
                .collect();

            let selecionado = SELETOR_LIVRO.get();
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
                SELETOR_LIVRO.set(Some(id));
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
                                        .add_sized([38.0, 28.0], egui::Button::new(rotulo))
                                        .clicked()
                                    {
                                        ir = Some(c);
                                    }
                                }
                            });
                        });
                    if let Some(c) = ir {
                        app.ir_para(id, c, None);
                        app.seletor_livros = false;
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
                .fill(if ativo { p.gold_wash } else { p.surface });
                if ui.add(botao).clicked() {
                    *escolhido = Some(l.id);
                }
            }
        });
}

fn editor(ctx: &egui::Context, app: &mut BibliaApp, p: &Palette) {
    let atual = app
        .editor
        .as_ref()
        .map(|e| (e.versiculo_id, e.titulo.clone(), e.conteudo.clone()));
    let Some((versiculo_id, mut titulo, mut conteudo)) = atual else {
        return;
    };
    let referencia = referencia_do_versiculo(app, versiculo_id);
    let erro = ERRO_EDITOR.with(|e| e.borrow().clone());
    let mut salvar = false;
    let mut cancelar = false;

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
            ui.add_sized(
                [450.0, 32.0],
                egui::TextEdit::singleline(&mut titulo)
                    .hint_text(egui::RichText::new("Um título breve").color(p.ink_soft))
                    .background_color(p.surface),
            );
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

            ui.add_space(14.0);
            ui.horizontal(|ui| {
                if ui.button("Salvar anotação").clicked() {
                    if titulo.trim().is_empty() || conteudo.trim().is_empty() {
                        ERRO_EDITOR.with(|e| {
                            *e.borrow_mut() =
                                "Dê um título e escreva o conteúdo antes de salvar.".to_string();
                        });
                    } else {
                        salvar = true;
                    }
                }
                if ui.button("Cancelar").clicked() {
                    cancelar = true;
                }
            });
        });

    if resposta.should_close() {
        cancelar = true;
    }
    if cancelar {
        app.editor = None;
        ERRO_EDITOR.with(|e| e.borrow_mut().clear());
        return;
    }
    if let Some(e) = app.editor.as_mut() {
        e.titulo = titulo;
        e.conteudo = conteudo;
    }
    if salvar {
        app.salvar_anotacao();
        ERRO_EDITOR.with(|e| e.borrow_mut().clear());
    }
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

fn sobre(ctx: &egui::Context, app: &mut BibliaApp, p: &Palette) {
    let resposta = egui::containers::Modal::new(egui::Id::new("sobre"))
        .frame(moldura(p))
        .show(ctx, |ui| {
            ui.set_min_width(380.0);
            ui.label(
                egui::RichText::new("Bíblia Sagrada")
                    .size(19.0)
                    .strong()
                    .color(p.ink),
            );
            ui.add_space(10.0);
            ui.label(
                egui::RichText::new(
                    "Versão King James em português, disponível para leitura offline.",
                )
                .size(13.0)
                .color(p.ink),
            );
            ui.label(
                egui::RichText::new("66 livros, 1.189 capítulos e 31.102 versículos.")
                    .size(13.0)
                    .color(p.ink_soft),
            );
            ui.add_space(8.0);
            ui.label(
                egui::RichText::new(
                    "Seus favoritos e anotações ficam no banco local deste computador.",
                )
                .size(13.0)
                .color(p.ink_soft),
            );
            ui.label(
                egui::RichText::new(
                    "Licença MIT. Fontes Literata e Source Sans 3 sob licença OFL.",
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
    let resposta = egui::containers::Modal::new(egui::Id::new("atalhos"))
        .frame(moldura(p))
        .show(ctx, |ui| {
            ui.set_min_width(360.0);
            ui.label(
                egui::RichText::new("Atalhos de teclado")
                    .size(19.0)
                    .strong()
                    .color(p.ink),
            );
            ui.add_space(10.0);
            for (atalho, acao) in [
                ("Ctrl + K", "Buscar"),
                ("Ctrl + ,", "Configurações"),
                ("← / →", "Capítulo anterior ou seguinte"),
                ("↑ / ↓", "Versículo anterior ou seguinte"),
                ("F", "Favoritar versículo"),
                ("N", "Anotar versículo"),
                ("Ctrl + = / Ctrl + -", "Aumentar ou reduzir o texto"),
                ("Ctrl + D", "Alternar tema"),
                ("Esc", "Fechar janela aberta"),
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
