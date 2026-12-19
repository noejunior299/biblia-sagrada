//! Página Bíblia (#18/#42).
//!
//! #56: sem consulta SQLite nem `.clone()` por frame; lê `app.versiculos` /
//! `app.livros` por referência e aplica ações após renderizar.

use eframe::egui;

use crate::app::{BibliaApp, JANELA_VERSICULOS_RAIO};
use crate::data::models::Livro;
use crate::i18n::pt;
use crate::theme::{self, Palette};

/// Ação adiada (#56).
enum BibliaAcao {
    IrPara(i64, i32),
    ToggleFavorito(i64),
    Copiar(i64),
    Anotar(i64),
    SalvarTrecho,
    RemoverTrecho(i64),
    CentralizarVersiculo,
    AlternarFala,
    CopiarCapitulo,
    SalvarCapituloPdf,
    ExpandirAntes(usize),
    ExpandirDepois(usize),
}

pub fn ui(ui: &mut egui::Ui, app: &mut BibliaApp) {
    let p = theme::palette(app.tema_efetivo());

    let nome = app
        .livros
        .get(app.livro_idx)
        .map(|l| l.nome.clone())
        .unwrap_or_else(|| pt::PAGINA_BIBLIA.to_string());
    let total = app
        .livros
        .get(app.livro_idx)
        .map(|l| l.capitulos_total)
        .unwrap_or(1)
        .max(1);
    let capitulo = app.capitulo;
    let anterior = vizinho(&app.livros, app.livro_idx, capitulo, false);
    let seguinte = vizinho(&app.livros, app.livro_idx, capitulo, true);
    let pode_voltar = anterior.is_some();
    let pode_avancar = seguinte.is_some();
    let mut acao: Option<BibliaAcao> = None;
    // #90: marcação de capítulo lido aplicada após os borrows.
    let mut marcar_lido: Option<bool> = None;
    let mut abrir_seletor = false;

    // Barra de referência única. Rótulos textuais: os glifos de seta não são
    // cobertos pela fonte embutida e apareceriam como "?" em alguns sistemas.
    ui.horizontal(|ui| {
        let botao_voltar = egui::Button::new(egui::RichText::new(pt::ANTERIOR).size(12.0))
            .min_size(egui::vec2(theme::ALVO_MINIMO, theme::ALVO_MINIMO));
        if ui.add_enabled(pode_voltar, botao_voltar).clicked() {
            if let Some((id, _, cap)) = anterior.as_ref() {
                acao = Some(BibliaAcao::IrPara(*id, *cap));
            }
        }
        ui.add_space(6.0);
        // #189: alvos mínimos de 44px também no nome do livro.
        if ui
            .add(
                egui::Button::new(egui::RichText::new(nome.clone()).strong().color(p.ink))
                    .min_size(egui::vec2(theme::ALVO_MINIMO, theme::ALVO_MINIMO)),
            )
            .clicked()
        {
            abrir_seletor = true;
        }
        ui.label(
            egui::RichText::new(format!("{} / {}", capitulo, total))
                .size(12.0)
                .color(p.ink_soft),
        );
        let botao_avancar = egui::Button::new(egui::RichText::new(pt::PROXIMO).size(12.0))
            .min_size(egui::vec2(theme::ALVO_MINIMO, theme::ALVO_MINIMO));
        if ui.add_enabled(pode_avancar, botao_avancar).clicked() {
            if let Some((id, _, cap)) = seguinte.as_ref() {
                acao = Some(BibliaAcao::IrPara(*id, *cap));
            }
        }
        ui.add_space(10.0);
        if ui
            .add(
                egui::Button::new(pt::ESCOLHER_LIVRO)
                    .min_size(egui::vec2(theme::ALVO_MINIMO, theme::ALVO_MINIMO)),
            )
            .clicked()
        {
            abrir_seletor = true;
        }
        ui.add_space(10.0);
        // #154: ouvir o capítulo em voz alta (TTS do sistema) / parar.
        let rotulo_fala = if app.falando() {
            pt::PARAR_DE_OUVIR
        } else {
            pt::OUVIR_CAPITULO
        };
        if ui
            .add_enabled(
                app.falando() || !app.versiculos.is_empty(),
                egui::Button::new(rotulo_fala)
                    .min_size(egui::vec2(theme::ALVO_MINIMO, theme::ALVO_MINIMO)),
            )
            .clicked()
        {
            acao = Some(BibliaAcao::AlternarFala);
        }
        ui.add_space(10.0);
        // #181: salvar/copiar o capítulo aberto, sem exportar tudo.
        if ui
            .add_enabled(
                !app.versiculos.is_empty(),
                egui::Button::new(pt::SALVAR_CAPITULO_PDF)
                    .min_size(egui::vec2(theme::ALVO_MINIMO, theme::ALVO_MINIMO)),
            )
            .clicked()
        {
            acao = Some(BibliaAcao::SalvarCapituloPdf);
        }
        if ui
            .add_enabled(
                !app.versiculos.is_empty(),
                egui::Button::new(pt::COPIAR_CAPITULO)
                    .min_size(egui::vec2(theme::ALVO_MINIMO, theme::ALVO_MINIMO)),
            )
            .clicked()
        {
            acao = Some(BibliaAcao::CopiarCapitulo);
        }
    });
    ui.add_space(8.0);
    ui.separator();
    ui.add_space(20.0);

    // #56: sem `app.versiculos.clone()` por frame; empresta `app.versiculos`.
    let tamanho = app.tamanho_fonte.px() + 2.0;

    // Coluna de leitura centralizada, com medida controlada.
    let largura_total = ui.available_width().min(ui.ctx().content_rect().width());
    let largura = largura_total.min(660.0);
    let recuo = ((largura_total - largura) / 2.0).max(0.0);
    let n_versiculos = app.versiculos.len();
    let mostrar_numeros = app.mostrar_numeros;
    let modo_foco = app.modo_foco;
    let versiculo_sel = app.versiculo_sel;
    // #176: renderiza só uma janela (±40) em torno da seleção/âncora;
    // capítulos longos (Salmo 119) não pagam os 176 versículos por frame.
    // Setas de teclado movem a seleção e a janela segue (ver `atalhos`).
    let livro_id_atual = app.livros.get(app.livro_idx).map(|l| l.id).unwrap_or(0);
    let chave_janela = (livro_id_atual, capitulo);
    if app.ui.biblia_janela_chave != chave_janela {
        app.ui.biblia_janela_chave = chave_janela;
        app.ui.biblia_janela_inicio = 0;
        app.ui.biblia_janela_ancora = None;
    }
    let sel_idx = app
        .ui
        .biblia_janela_ancora
        .filter(|a| *a < n_versiculos)
        .or_else(|| versiculo_sel.and_then(|n| app.versiculos.iter().position(|v| v.numero == n)));
    let janela_inicio =
        crate::app::janela_ajustada(app.ui.biblia_janela_inicio, sel_idx, n_versiculos);
    app.ui.biblia_janela_inicio = janela_inicio;
    let janela_fim = (janela_inicio + 2 * JANELA_VERSICULOS_RAIO + 1).min(n_versiculos);
    ui.horizontal(|ui| {
        ui.add_space(recuo);
        ui.allocate_ui_with_layout(
            egui::vec2(largura, 0.0),
            egui::Layout::top_down(egui::Align::LEFT),
            |ui| {
                ui.label(
                    egui::RichText::new(format!("{} {}", nome, capitulo))
                        .font(egui::FontId::new(
                            26.0,
                            egui::FontFamily::Name(theme::ESCRITURA.into()),
                        ))
                        .color(p.ink),
                );
                ui.label(
                    egui::RichText::new(format!("{} versículos", n_versiculos))
                        .size(12.0)
                        .color(p.ink_soft),
                );
                ui.add_space(24.0);

                // #108: painel de marcador por trecho.
                ui.label(
                    egui::RichText::new(pt::MARCADOR_POR_TRECHO)
                        .strong()
                        .color(p.ink),
                );
                ui.horizontal_wrapped(|ui| {
                    let maximo = n_versiculos.max(1) as i32;
                    ui.label(pt::DE);
                    // #183: nome acessível nos controles do trecho (kittest).
                    let resp_inicio = ui.add(
                        egui::DragValue::new(&mut app.ui.trecho_inicio)
                            .range(1..=maximo)
                            .speed(0.0),
                    );
                    crate::a11y::widget_info(
                        &resp_inicio,
                        egui::Role::SpinButton,
                        "Versículo inicial do trecho",
                        true,
                    );
                    ui.label(pt::ATE);
                    let resp_fim = ui.add(
                        egui::DragValue::new(&mut app.ui.trecho_fim)
                            .range(1..=maximo)
                            .speed(0.0),
                    );
                    crate::a11y::widget_info(
                        &resp_fim,
                        egui::Role::SpinButton,
                        "Versículo final do trecho",
                        true,
                    );
                    let rotulo_cor = app
                        .ui
                        .trecho_cor
                        .as_deref()
                        .and_then(theme::rotulo_marcador)
                        .unwrap_or("Sem cor");
                    let resp_cor = egui::ComboBox::from_id_salt("biblia-trecho-cor")
                        .selected_text(rotulo_cor)
                        .show_ui(ui, |ui| {
                            ui.selectable_value(&mut app.ui.trecho_cor, None, "Sem cor");
                            for (slug, rotulo, _) in theme::CORES_MARCADOR {
                                ui.selectable_value(
                                    &mut app.ui.trecho_cor,
                                    Some((*slug).to_string()),
                                    rotulo,
                                );
                            }
                        });
                    crate::a11y::widget_info(
                        &resp_cor.response,
                        egui::Role::ComboBox,
                        "Cor do marcador por trecho",
                        true,
                    );
                    ui.add(
                        egui::TextEdit::singleline(&mut app.ui.trecho_nota)
                            .hint_text(pt::NOTA_OPCIONAL)
                            .desired_width(180.0),
                    );
                    if theme::botao_primario(ui, "Salvar trecho", &p).clicked() {
                        acao = Some(BibliaAcao::SalvarTrecho);
                    }
                    // #114: rolar de volta até o versículo selecionado (uma vez).
                    if ui
                        .add_enabled(
                            app.versiculo_sel.is_some(),
                            egui::Button::new(pt::CENTRALIZAR_VERSICULO)
                                .min_size(egui::vec2(theme::ALVO_MINIMO, theme::ALVO_MINIMO)),
                        )
                        .clicked()
                    {
                        acao = Some(BibliaAcao::CentralizarVersiculo);
                    }
                });
                // #128: também sem clone por frame — iteração por referência.
                for trecho in app.marcadores_trecho.iter() {
                    ui.horizontal(|ui| {
                        let rotulo = format!(
                            "{} {}:{}–{}",
                            trecho.abreviacao,
                            trecho.capitulo,
                            trecho.versiculo_inicio,
                            trecho.versiculo_fim
                        );
                        ui.label(egui::RichText::new(rotulo).color(p.gold));
                        if !trecho.nota.is_empty() {
                            ui.label(egui::RichText::new(trecho.nota.clone()).color(p.ink_soft));
                        }
                        if theme::botao_acao(
                            ui,
                            "Remover",
                            "Remover este marcador por trecho",
                            p.wine,
                            &p,
                        )
                        .clicked()
                        {
                            acao = Some(BibliaAcao::RemoverTrecho(trecho.id));
                        }
                    });
                }
                ui.add_space(18.0);

                // #176: fora da janela, botões expandem a renderização.
                if janela_inicio > 0
                    && ui
                        .add(
                            egui::Button::new(pt::MOSTRAR_ANTERIORES)
                                .min_size(egui::vec2(theme::ALVO_MINIMO, theme::ALVO_MINIMO)),
                        )
                        .clicked()
                {
                    acao = Some(BibliaAcao::ExpandirAntes(janela_inicio));
                }

                // Leitura sem mutar `app` dentro do laço; ações adiadas.
                // #128: sem clone da lista por frame — índice e campos copiados;
                // o borrow do texto dura só a criação do rótulo (ver abaixo).
                for idx in janela_inicio..janela_fim {
                    let vid = app.versiculos[idx].id;
                    let numero = app.versiculos[idx].numero;
                    let favorito = app.favoritos_ids.contains(&vid);
                    let selecionado = versiculo_sel == Some(numero);
                    ui.horizontal(|ui| {
                        let (marca, _) =
                            ui.allocate_exact_size(egui::vec2(2.0, 20.0), egui::Sense::hover());
                        if selecionado {
                            ui.painter().rect_filled(marca, 0.0, p.gold);
                        }
                        if mostrar_numeros {
                            ui.add_sized(
                                [32.0, 20.0],
                                egui::Label::new(
                                    egui::RichText::new(numero.to_string())
                                        .font(egui::FontId::new(
                                            12.0,
                                            egui::FontFamily::Name(theme::ESCRITURA.into()),
                                        ))
                                        .strong()
                                        .color(p.gold),
                                ),
                            );
                        } else {
                            ui.add_space(32.0);
                        }
                        ui.vertical(|ui| {
                            // #61 WCAG 2.1.1/4.1.2: versículo **focável**,
                            // operável por teclado, com rótulo acessível e
                            // `widget_info`. Enter/Espaço seleciona.
                            // #81: fundo suave com a cor do marcador do
                            // favorito, se houver; sem marcador nada muda.
                            // #148: mapa pré-computado (sem varrer favoritos por frame).
                            let marcador_favorito = app.cores_favoritos.get(&vid).copied();
                            // #108: trecho (intervalo) tem precedência.
                            let marcador_trecho = app
                                .marcadores_trecho
                                .iter()
                                .find(|t| numero >= t.versiculo_inicio && numero <= t.versiculo_fim)
                                .and_then(|t| t.cor.as_deref())
                                .and_then(theme::cor_marcador);
                            let marcador = marcador_trecho.or(marcador_favorito);
                            // #128: o borrow do texto vive só neste bloco (cria o
                            // rótulo e a referência acessível); depois dele as
                            // mutações de `app` (seleção, referências) são livres.
                            let (resp, referencia) = {
                                let texto = &app.versiculos[idx].texto;
                                let mut texto_versiculo = egui::RichText::new(texto)
                                    .font(egui::FontId::new(
                                        tamanho,
                                        egui::FontFamily::Name(theme::ESCRITURA.into()),
                                    ))
                                    .color(p.ink);
                                if let Some(cor) = marcador {
                                    texto_versiculo = texto_versiculo.background_color(
                                        egui::Color32::from_rgba_unmultiplied(
                                            cor.r(),
                                            cor.g(),
                                            cor.b(),
                                            40,
                                        ),
                                    );
                                }
                                let resp = ui.selectable_label(selecionado, texto_versiculo);
                                let referencia = format!("Versículo {numero}: {texto}");
                                (resp, referencia)
                            };
                            // #114/#126: brilho dourado sob o mouse como **contorno**
                            // (não preenchimento) — não tinge o texto nem invade
                            // o versículo vizinho.
                            if resp.hovered() {
                                ui.painter().rect_stroke(
                                    resp.rect.expand(4.0),
                                    egui::CornerRadius::same(8),
                                    egui::Stroke::new(
                                        1.5_f32,
                                        egui::Color32::from_rgba_unmultiplied(
                                            p.gold.r(),
                                            p.gold.g(),
                                            p.gold.b(),
                                            160,
                                        ),
                                    ),
                                    egui::StrokeKind::Inside,
                                );
                            }
                            // #175: destaque temporário (~3s) ao centralizar.
                            if let Some((numero_destaque, desde)) = app.destaque_versiculo {
                                if numero_destaque == numero {
                                    let agora = std::time::Instant::now();
                                    if crate::app::destaque_ainda_ativo(desde, agora) {
                                        ui.painter().rect_filled(
                                            resp.rect.expand(6.0),
                                            egui::CornerRadius::same(8),
                                            egui::Color32::from_rgba_unmultiplied(
                                                p.gold.r(),
                                                p.gold.g(),
                                                p.gold.b(),
                                                55,
                                            ),
                                        );
                                        ui.painter().rect_stroke(
                                            resp.rect.expand(6.0),
                                            egui::CornerRadius::same(8),
                                            egui::Stroke::new(
                                                2.5_f32,
                                                egui::Color32::from_rgba_unmultiplied(
                                                    p.gold.r(),
                                                    p.gold.g(),
                                                    p.gold.b(),
                                                    220,
                                                ),
                                            ),
                                            egui::StrokeKind::Inside,
                                        );
                                        let restante = crate::app::DESTAQUE_VERSICULO_DURACAO
                                            .saturating_sub(agora.duration_since(desde));
                                        ui.ctx().request_repaint_after(restante);
                                    } else {
                                        app.destaque_versiculo = None;
                                    }
                                }
                            }
                            crate::a11y::selecionavel(&resp, referencia, selecionado);
                            // Rola até o versículo só quando a navegação pediu
                            // (ex.: referência / versículo do dia); depois o
                            // usuário rola livremente sem ser puxado de volta.
                            if app.scroll_pendente && selecionado {
                                resp.scroll_to_me(Some(egui::Align::Center)); // #54
                            }
                            // #114: duplo clique abre a anotação do versículo.
                            if resp.double_clicked() {
                                acao = Some(BibliaAcao::Anotar(vid));
                            } else if resp.clicked()
                                || resp.has_focus()
                                    && resp.ctx.input(|i| {
                                        i.key_pressed(egui::Key::Enter)
                                            || i.key_pressed(egui::Key::Space)
                                    })
                            {
                                app.versiculo_sel = Some(numero);
                                app.ui.trecho_inicio = numero;
                                app.ui.trecho_fim = numero;
                                // #175/#176: seleção manual limpa destaque e
                                // devolve a janela para seguir a seleção.
                                app.destaque_versiculo = None;
                                app.ui.biblia_janela_ancora = None;
                            }
                            ui.add_space(4.0);

                            // No modo foco as ações se recolhem junto com a
                            // sidebar: sobra apenas o texto e a navegação.
                            if !modo_foco {
                                ui.horizontal(|ui| {
                                    let (rotulo, dica, cor) = if favorito {
                                        (
                                            pt::REMOVER_FAVORITO,
                                            "Remover este versículo dos favoritos",
                                            p.wine,
                                        )
                                    } else {
                                        (
                                            pt::FAVORITAR,
                                            "Guardar este versículo entre os favoritos",
                                            p.ink_soft,
                                        )
                                    };
                                    if theme::botao_acao(ui, rotulo, dica, cor, &p).clicked() {
                                        acao = Some(BibliaAcao::ToggleFavorito(vid));
                                    }
                                    if theme::botao_acao(
                                        ui,
                                        pt::COPIAR,
                                        "Copiar o texto deste versículo",
                                        p.ink_soft,
                                        &p,
                                    )
                                    .clicked()
                                    {
                                        acao = Some(BibliaAcao::Copiar(vid));
                                    }
                                    if theme::botao_acao(
                                        ui,
                                        pt::ANOTAR,
                                        "Escrever uma anotação sobre este versículo",
                                        p.ink_soft,
                                        &p,
                                    )
                                    .clicked()
                                    {
                                        acao = Some(BibliaAcao::Anotar(vid));
                                    }
                                    // Referências cruzadas (#57): painel por versículo.
                                    let refs_aberta =
                                        app.referencias_cruzadas_versiculo == Some(vid);
                                    let (rotulo_refs, dica_refs, cor_refs) = if refs_aberta {
                                        (
                                            "Referências ✓",
                                            "Fechar referências cruzadas deste versículo",
                                            p.gold,
                                        )
                                    } else {
                                        (
                                            pt::REFERENCIAS,
                                            "Ver versículos relacionados a este versículo",
                                            p.ink_soft,
                                        )
                                    };
                                    if theme::botao_acao(ui, rotulo_refs, dica_refs, cor_refs, &p)
                                        .clicked()
                                    {
                                        app.toggle_referencias_cruzadas(vid);
                                    }
                                });
                            }
                            if app.referencias_cruzadas_versiculo == Some(vid) {
                                ui.add_space(8.0);
                                crate::ui::referencias::painel(ui, app, vid, &p);
                            }
                        });
                    });
                    ui.add_space(14.0);
                }

                if janela_fim < n_versiculos
                    && ui
                        .add(
                            egui::Button::new(pt::MOSTRAR_POSTERIORES)
                                .min_size(egui::vec2(theme::ALVO_MINIMO, theme::ALVO_MINIMO)),
                        )
                        .clicked()
                {
                    acao = Some(BibliaAcao::ExpandirDepois(janela_fim));
                }

                ui.add_space(22.0);
                ui.separator();
                ui.add_space(10.0);
                navegacao_inferior(ui, &p, anterior.as_ref(), seguinte.as_ref(), &mut acao);

                // #90: fim da página — registrar leitura do capítulo.
                ui.add_space(12.0);
                ui.horizontal(|ui| {
                    let mut lido = app.capitulo_lido;
                    if ui.checkbox(&mut lido, pt::CAPITULO_LIDO).changed() {
                        marcar_lido = Some(lido);
                    }
                    if lido {
                        ui.label(
                            egui::RichText::new(pt::SINCRONIZADO_COM_OS_PLANOS_DE_LEITURA)
                                .size(11.0)
                                .color(p.ink_soft),
                        );
                    }
                });
            },
        );
        // Rolagem automática só uma vez; depois o usuário rola livremente.
        app.scroll_pendente = false;
    });
    ui.add_space(24.0);

    // #56: aplica ações após liberar os borrows.
    if abrir_seletor {
        app.seletor_livros = true;
        app.set_status("Escolha um livro e um capítulo.");
    }
    if let Some(lido) = marcar_lido {
        app.definir_capitulo_lido(lido);
    }
    match acao {
        Some(BibliaAcao::IrPara(id, cap)) => app.ir_para(id, cap, None),
        Some(BibliaAcao::ToggleFavorito(id)) => app.toggle_favorito(id),
        Some(BibliaAcao::Copiar(id)) => app.copiar(id),
        Some(BibliaAcao::Anotar(id)) => app.editar_anotacao(id, None),
        Some(BibliaAcao::SalvarTrecho) => app.salvar_marcador_trecho_atual(),
        Some(BibliaAcao::RemoverTrecho(id)) => app.remover_marcador_trecho(id),
        Some(BibliaAcao::CentralizarVersiculo) => {
            // #175: rola (#54) e destaca por ~3s (limpo na seleção manual).
            app.ui.biblia_janela_ancora = None;
            app.centralizar_versiculo_selecionado();
        }
        Some(BibliaAcao::AlternarFala) => app.alternar_fala(),
        Some(BibliaAcao::CopiarCapitulo) => {
            let texto = app.texto_capitulo_atual();
            ui.ctx().copy_text(texto);
            app.set_status("Capítulo copiado");
        }
        Some(BibliaAcao::SalvarCapituloPdf) => {
            // #181/#147: destino no diálogo nativo; cancelar não escreve nada.
            match crate::app::dialogo_salvar_exportacao("pdf", "PDF") {
                Some(destino) => match app.exportar_capitulo_pdf_atual(&destino) {
                    Ok(()) => app.set_status(format!("Capítulo salvo em {}", destino.display())),
                    Err(erro) => {
                        app.set_status(format!("Não foi possível salvar o capítulo: {erro}"))
                    }
                },
                None => app.set_status("Exportação do capítulo cancelada."),
            }
        }
        Some(BibliaAcao::ExpandirAntes(inicio)) => {
            let diametro = 2 * JANELA_VERSICULOS_RAIO + 1;
            app.ui.biblia_janela_inicio = inicio.saturating_sub(diametro);
            app.ui.biblia_janela_ancora = Some(app.ui.biblia_janela_inicio);
        }
        Some(BibliaAcao::ExpandirDepois(fim)) => {
            app.ui.biblia_janela_inicio = fim;
            app.ui.biblia_janela_ancora = Some(fim);
        }
        None => {}
    }
}

/// Próximo capítulo (ou primeiro capítulo do livro seguinte), se existir.
/// Devolve `(id, abreviacao, capitulo)`; `abreviacao` é próprio (não `.clone()` app-wide).
fn vizinho(
    livros: &[Livro],
    indice: usize,
    capitulo: i32,
    avancar: bool,
) -> Option<(i64, String, i32)> {
    if avancar {
        if let Some(l) = livros.get(indice) {
            if capitulo < l.capitulos_total {
                return Some((l.id, l.abreviacao.clone(), capitulo + 1));
            }
        }
        livros
            .get(indice + 1)
            .map(|l| (l.id, l.abreviacao.clone(), 1))
    } else {
        if capitulo > 1 {
            return livros
                .get(indice)
                .map(|l| (l.id, l.abreviacao.clone(), capitulo - 1));
        }
        if indice == 0 {
            None
        } else {
            livros
                .get(indice - 1)
                .map(|l| (l.id, l.abreviacao.clone(), l.capitulos_total))
        }
    }
}

fn navegacao_inferior(
    ui: &mut egui::Ui,
    p: &Palette,
    anterior: Option<&(i64, String, i32)>,
    seguinte: Option<&(i64, String, i32)>,
    acao: &mut Option<BibliaAcao>,
) {
    let tem_anterior = anterior.is_some();
    let tem_seguinte = seguinte.is_some();
    let rotulo_anterior = anterior
        .map(|(_, a, c)| format!("Anterior: {} {}", a, c))
        .unwrap_or_else(|| "Início".to_string());
    let rotulo_seguinte = seguinte
        .map(|(_, a, c)| format!("Próximo: {} {}", a, c))
        .unwrap_or_else(|| "Fim".to_string());

    let alvo = egui::vec2(theme::ALVO_MINIMO, theme::ALVO_MINIMO);
    ui.columns(2, |colunas| {
        let (esquerda, direita) = colunas.split_at_mut(1);
        if esquerda[0]
            .add_enabled(
                tem_anterior,
                egui::Button::new(
                    egui::RichText::new(rotulo_anterior)
                        .size(12.0)
                        .color(p.ink_soft),
                )
                .min_size(alvo),
            )
            .clicked()
        {
            if let Some((id, _, cap)) = anterior {
                *acao = Some(BibliaAcao::IrPara(*id, *cap));
            }
        }
        direita[0].with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if ui
                .add_enabled(
                    tem_seguinte,
                    egui::Button::new(
                        egui::RichText::new(rotulo_seguinte)
                            .size(12.0)
                            .color(p.ink_soft),
                    )
                    .min_size(alvo),
                )
                .clicked()
            {
                if let Some((id, _, cap)) = seguinte {
                    *acao = Some(BibliaAcao::IrPara(*id, *cap));
                }
            }
        });
    });
}
