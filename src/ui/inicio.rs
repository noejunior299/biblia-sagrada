use chrono::{Datelike, Local, Timelike};
use eframe::egui;

use crate::app::{BibliaApp, Pagina};
use crate::i18n::pt;
use crate::theme::{self, Palette};

pub fn ui(ui: &mut egui::Ui, app: &mut BibliaApp) {
    let p = theme::palette(app.tema_efetivo());

    ui.add_space(28.0);
    ui.label(
        egui::RichText::new(saudacao())
            .size(26.0)
            .strong()
            .color(p.ink),
    );
    ui.label(
        egui::RichText::new(pt::QUE_A_PALAVRA_DE_DEUS_ILUMINE_O_SEU_DIA)
            .size(14.0)
            .color(p.ink_soft),
    );
    ui.add_space(26.0);

    versiculo_do_dia(ui, app, &p);

    // #53: `historico*`/`favoritos`/`anotacoes` não são `unwrap_or_default()`.
    // Falha de leitura vira aviso não-bloqueante; nunca lista vazia como se
    // não houvesse dados.
    let mut erro_leitura: Option<String> = None;
    // #127: leituras cacheadas no estado (sem SQL por frame).
    let historico = match app.dados_em_cache("historico_capitulos", |db| db.historico()) {
        Ok(v) => v,
        Err(erro) => {
            erro_leitura = Some(format!("Histórico indisponível: {erro}"));
            Vec::new()
        }
    };
    let versiculos_visitados =
        match app.dados_em_cache("historico_versiculos", |db| db.historico_versiculos()) {
            Ok(v) => v,
            Err(erro) => {
                erro_leitura = Some(format!("Versículos visitados indisponíveis: {erro}"));
                Vec::new()
            }
        };
    // #149: favoritos/anotações vêm do estado (já recarregado nas mutações) —
    // sem consulta nem clone de coleção por frame. As seções abaixo usam
    // laços por índice com ação adiada para não segurar borrow de `app`.
    if let Some(msg) = &erro_leitura {
        app.set_status(msg.clone());
        theme::aviso_erro(ui, msg);
    }

    ui.add_space(30.0);
    titulo(ui, "Continue de onde parou", &p);
    match historico.first() {
        Some(h) => {
            ui.label(
                egui::RichText::new(format!("{} {}", h.livro_nome, h.capitulo))
                    .font(escritura(app, 20.0))
                    .color(p.ink),
            );
            ui.label(
                egui::RichText::new(crate::util::data_relativa(&h.acessado_em))
                    .size(12.0)
                    .color(p.ink_soft),
            );
            ui.add_space(6.0);
            if theme::botao_primario(ui, "Continuar leitura", &p).clicked() {
                app.ir_para(h.livro_id, h.capitulo, None);
            }
        }
        None => match versiculos_visitados.first() {
            // Sem capítulos no histórico, o último versículo visitado é o
            // ponto mais próximo de onde a leitura parou.
            Some(v) => {
                ui.label(
                    egui::RichText::new(crate::util::referencia(
                        &v.abreviacao,
                        v.capitulo,
                        v.numero,
                    ))
                    .font(escritura(app, 20.0))
                    .color(p.ink),
                );
                ui.label(
                    egui::RichText::new(crate::util::data_relativa(&v.acessado_em))
                        .size(12.0)
                        .color(p.ink_soft),
                );
                ui.add_space(6.0);
                if theme::botao_primario(ui, "Continuar leitura", &p).clicked() {
                    app.abrir_versiculo(v.versiculo_id);
                }
            }
            None => {
                ui.label(
                    egui::RichText::new(
                        "Sua leitura aparece aqui assim que você abrir um capítulo.",
                    )
                    .size(13.0)
                    .color(p.ink_soft),
                );
                ui.add_space(6.0);
                if ui.button(pt::ABRIR_A_BIBLIA).clicked() {
                    app.navegar(Pagina::Biblia);
                }
            }
        },
    }

    ui.add_space(28.0);
    titulo(ui, "Leitura recente", &p);
    let capitulos_recentes: Vec<_> = historico.iter().skip(1).take(4).collect();
    let usar_versiculos = capitulos_recentes.is_empty();
    if !usar_versiculos {
        for h in capitulos_recentes {
            let rotulo = format!(
                "{} {}   {}",
                h.abreviacao,
                h.capitulo,
                crate::util::data_relativa(&h.acessado_em)
            );
            if ui.button(rotulo).clicked() {
                app.ir_para(h.livro_id, h.capitulo, None);
            }
        }
    } else if !versiculos_visitados.is_empty() {
        // Fallback (#30): um único capítulo no histórico não é "nenhuma
        // leitura". Os versículos visitados preenchem a lista.
        for h in versiculos_visitados.iter().take(4) {
            let rotulo = format!(
                "{}   {}",
                crate::util::referencia(&h.abreviacao, h.capitulo, h.numero),
                crate::util::data_relativa(&h.acessado_em)
            );
            if ui.button(rotulo).clicked() {
                app.abrir_versiculo(h.versiculo_id);
            }
        }
    } else {
        // Uma única orientação: nunca duas mensagens vazias na mesma tela.
        ui.label(
            egui::RichText::new(
                "Nenhuma leitura recente ainda. Abra um capítulo ou um versículo para começar.",
            )
            .size(13.0)
            .color(p.ink_soft),
        );
    }

    // Quando os versículos já serviram de fallback, a seção abaixo seria
    // duplicada — por isso ela só aparece se houver capítulos recentes.
    if !usar_versiculos {
        ui.add_space(28.0);
        titulo(ui, "Versículos visitados", &p);
        if versiculos_visitados.is_empty() {
            ui.label(
                egui::RichText::new(
                    "Abra um versículo pela busca ou pela leitura para guardá-lo aqui.",
                )
                .size(13.0)
                .color(p.ink_soft),
            );
        } else {
            for h in versiculos_visitados.iter().take(5) {
                let referencia = crate::util::referencia(&h.abreviacao, h.capitulo, h.numero);
                let quando = crate::util::data_relativa(&h.acessado_em);
                let id = h.versiculo_id;
                let trecho = crate::util::truncar(&h.texto, 88);

                ui.horizontal(|ui| {
                    ui.label(
                        egui::RichText::new(referencia)
                            .size(12.0)
                            .strong()
                            .color(p.gold),
                    );
                    ui.label(egui::RichText::new(quando).size(12.0).color(p.ink_soft));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui
                            .button(egui::RichText::new(pt::ABRIR).color(p.ink))
                            .clicked()
                        {
                            app.abrir_versiculo(id);
                        }
                    });
                });
                ui.label(egui::RichText::new(trecho).size(13.0).color(p.ink_soft));
                ui.add_space(8.0);
            }
        }
    }

    // #155: tempo de leitura dos últimos 7 dias (barras proporcionais).
    ui.add_space(28.0);
    titulo(ui, "Tempo de leitura", &p);
    let hoje = Local::now().date_naive();
    let inicio_janela = (hoje - chrono::Duration::days(6))
        .format("%Y-%m-%d")
        .to_string();
    let fim_janela = hoje.format("%Y-%m-%d").to_string();
    match app.dados_em_cache("tempo_leitura_semana", |db| {
        db.tempo_leitura_entre(&inicio_janela, &fim_janela)
    }) {
        Ok(registros) => {
            let mut dias: Vec<(String, u64)> = Vec::with_capacity(7);
            for desloc in (0..7).rev() {
                let dia = (hoje - chrono::Duration::days(desloc))
                    .format("%Y-%m-%d")
                    .to_string();
                let segundos = registros
                    .iter()
                    .find(|(d, _)| d == &dia)
                    .map(|(_, s)| *s)
                    .unwrap_or(0);
                dias.push((dia, segundos));
            }
            let total_min = dias.iter().map(|d| d.1).sum::<u64>() / 60;
            ui.label(
                egui::RichText::new(format!("{total_min} min de leitura nos últimos 7 dias"))
                    .size(13.0)
                    .color(p.ink_soft),
            );
            ui.add_space(6.0);
            let maximo = dias.iter().map(|d| d.1).max().unwrap_or(0).max(1) as f32;
            ui.horizontal(|ui| {
                for (dia, segundos) in &dias {
                    ui.vertical(|ui| {
                        let altura_barra = (*segundos as f32 / maximo) * 44.0;
                        let (rect, _) =
                            ui.allocate_exact_size(egui::vec2(30.0, 60.0), egui::Sense::hover());
                        if *segundos > 0 {
                            let base = rect.max.y - 16.0;
                            let barra = egui::Rect::from_min_max(
                                egui::pos2(rect.min.x + 5.0, base - altura_barra),
                                egui::pos2(rect.max.x - 5.0, base),
                            );
                            ui.painter().rect_filled(barra, 3.0, p.gold);
                        }
                        let rotulo_dia = dia
                            .parse::<chrono::NaiveDate>()
                            .map(|d| match d.weekday() {
                                chrono::Weekday::Mon => "Seg",
                                chrono::Weekday::Tue => "Ter",
                                chrono::Weekday::Wed => "Qua",
                                chrono::Weekday::Thu => "Qui",
                                chrono::Weekday::Fri => "Sex",
                                chrono::Weekday::Sat => "Sáb",
                                chrono::Weekday::Sun => "Dom",
                            })
                            .unwrap_or("");
                        ui.label(egui::RichText::new(rotulo_dia).size(10.0).color(p.ink_soft));
                    });
                }
            });
        }
        Err(erro) => {
            theme::aviso_erro(ui, &format!("Tempo de leitura indisponível: {erro}"));
        }
    }

    ui.add_space(28.0);
    titulo(ui, "Favoritos recentes", &p);
    if app.favoritos.is_empty() {
        ui.label(
            egui::RichText::new(
                "Nenhum favorito ainda. Use o botão Favoritar ao lado de um versículo.",
            )
            .size(13.0)
            .color(p.ink_soft),
        );
    } else {
        // #149: por índice no estado, com a abertura adiada para depois do laço.
        let mut abrir_favorito: Option<i64> = None;
        for f in app.favoritos.iter().take(3) {
            ui.horizontal(|ui| {
                ui.label(
                    egui::RichText::new(crate::util::referencia(
                        &f.abreviacao,
                        f.capitulo,
                        f.versiculo_numero,
                    ))
                    .size(12.0)
                    .strong()
                    .color(p.gold),
                );
                ui.label(
                    egui::RichText::new(crate::util::truncar(&f.texto, 64))
                        .size(12.0)
                        .color(p.ink_soft),
                );
                if ui.button(pt::LER).clicked() {
                    abrir_favorito = Some(f.versiculo_id);
                }
            });
        }
        if let Some(id) = abrir_favorito {
            app.abrir_versiculo(id);
        }
    }

    ui.add_space(28.0);
    titulo(ui, "Anotações recentes", &p);
    if app.anotacoes.is_empty() {
        ui.label(
            egui::RichText::new(
                "Nenhuma anotação ainda. Escreva o que um versículo desperta em você.",
            )
            .size(13.0)
            .color(p.ink_soft),
        );
    } else {
        // #149: por índice no estado, com a edição adiada para depois do laço.
        let mut abrir_anotacao: Option<(i64, i64)> = None;
        for a in app.anotacoes.iter().take(3) {
            ui.horizontal(|ui| {
                ui.label(
                    egui::RichText::new(&a.titulo)
                        .size(13.0)
                        .strong()
                        .color(p.ink),
                );
                ui.label(
                    egui::RichText::new(crate::util::referencia(
                        &a.abreviacao,
                        a.capitulo,
                        a.versiculo_numero,
                    ))
                    .size(12.0)
                    .color(p.gold),
                );
                if ui.button(pt::ABRIR).clicked() {
                    abrir_anotacao = Some((a.versiculo_id, a.id));
                }
            });
        }
        if let Some((versiculo_id, anotacao_id)) = abrir_anotacao {
            app.editar_anotacao(versiculo_id, Some(anotacao_id));
        }
    }

    ui.add_space(28.0);
    titulo(ui, "Ações rápidas", &p);
    ui.horizontal_wrapped(|ui| {
        if ui.button(pt::CONTINUAR_LEITURA).clicked() {
            if let Some(h) = historico.first() {
                app.ir_para(h.livro_id, h.capitulo, None);
            } else if let Some(v) = versiculos_visitados.first() {
                app.abrir_versiculo(v.versiculo_id);
            } else {
                app.navegar(Pagina::Biblia);
            }
        }
        if ui.button(pt::BUSCAR_VERSICULO).clicked() {
            app.navegar(Pagina::Busca);
        }
        if ui.button(pt::VER_FAVORITOS).clicked() {
            app.navegar(Pagina::Favoritos);
        }
        if ui.button(pt::VER_HISTORICO).clicked() {
            app.navegar(Pagina::Historico);
        }
        if ui.button(pt::NOVA_ANOTACAO).clicked() {
            // #53: erro propagado por `versiculo_para_anotacao`, não mascarado.
            match versiculo_para_anotacao(app) {
                Ok(Some(id)) => app.editar_anotacao(id, None),
                Ok(None) => {
                    app.navegar(Pagina::Biblia);
                    app.set_status("Abra um versículo na Bíblia para escrever uma anotação.");
                }
                Err(erro) => {
                    app.set_status(format!(
                        "Não foi possível localizar um versículo para anotar: {erro}."
                    ));
                }
            }
        }
    });
    ui.add_space(28.0);
}

fn titulo(ui: &mut egui::Ui, texto: &str, p: &Palette) {
    ui.label(egui::RichText::new(texto).size(16.0).strong().color(p.ink));
    ui.add_space(8.0);
}

fn escritura(app: &BibliaApp, extra: f32) -> egui::FontId {
    egui::FontId::new(
        app.tamanho_fonte.px() + extra,
        egui::FontFamily::Name(theme::ESCRITURA.into()),
    )
}

/// Mesmo comportamento do botão da tela Anotações (#40): usa o versículo
/// atual ou o mais próximo disponível — visitado recentemente, favorito,
/// anotado e, por fim, o primeiro da Bíblia.
///
/// #53: erros de dados NÃO são `.ok()` mascarados; propagamos
/// `Err(BibliaError)`. `Ok(None)` = nenhum versículo disponível.
fn versiculo_para_anotacao(
    app: &mut BibliaApp,
) -> Result<Option<i64>, crate::data::models::BibliaError> {
    if let Some(id) = app.versiculo_atual_id() {
        return Ok(Some(id));
    }
    // `historico_versiculos` (cacheado, #127) propaga erro (não `.ok()`).
    if let Some(h) = app
        .dados_em_cache("historico_versiculos", |db| db.historico_versiculos())?
        .first()
    {
        return Ok(Some(h.versiculo_id));
    }
    if let Some(f) = app.favoritos.first() {
        return Ok(Some(f.versiculo_id));
    }
    if let Some(a) = app.anotacoes.first() {
        return Ok(Some(a.versiculo_id));
    }
    let Some(livro) = app.livros.first() else {
        return Ok(None);
    };
    let versiculos = app.db.versiculos(livro.id, 1)?;
    Ok(versiculos.first().map(|v| v.id))
}

fn versiculo_do_dia(ui: &mut egui::Ui, app: &mut BibliaApp, p: &Palette) {
    // #53: `versiculo_dia` não é engolido. `Ok(None)` = sem versículo;
    // `Err` = falha de dados, mostrada como aviso não-bloqueante.
    let (versiculo, nome_livro) = match app.versiculo_do_dia() {
        Ok(Some(v)) => v,
        Ok(None) => return,
        Err(erro) => {
            theme::aviso_erro(ui, &format!("Versículo do dia indisponível: {erro}"));
            return;
        }
    };
    let abreviacao = app
        .livros
        .iter()
        .find(|l| l.id == versiculo.livro_id)
        .map(|l| l.abreviacao.clone())
        .unwrap_or(nome_livro);
    let referencia = crate::util::referencia(&abreviacao, versiculo.capitulo, versiculo.numero);

    let topo = ui.cursor().min.y;
    let esquerda = ui.cursor().min.x;
    ui.horizontal(|ui| {
        ui.add_space(16.0);
        ui.vertical(|ui| {
            ui.label(
                egui::RichText::new(pt::PAGINA_VERSICULO_DIA)
                    .size(12.0)
                    .color(p.ink_soft),
            );
            ui.add_space(8.0);
            ui.label(
                egui::RichText::new(&versiculo.texto)
                    .font(escritura(app, 4.0))
                    .color(p.ink),
            );
            ui.add_space(8.0);
            if ui
                .button(
                    egui::RichText::new(&referencia)
                        .size(13.0)
                        .strong()
                        .color(p.gold),
                )
                .clicked()
            {
                // Abre página limpa do versículo do dia (rolagem livre).
                app.navegar(Pagina::VersiculoDia);
            }
            ui.add_space(8.0);
            // #115: ações diretas no card, sem sair da Início.
            let favorito = app.favoritos.iter().any(|f| f.versiculo_id == versiculo.id);
            ui.horizontal_wrapped(|ui| {
                if theme::botao_acao(ui, "Copiar", "Copiar o versículo do dia", p.ink_soft, p)
                    .clicked()
                {
                    app.copiar(versiculo.id);
                }
                let (rotulo_fav, dica_fav) = if favorito {
                    (
                        "Remover favorito",
                        "Remover o versículo do dia dos favoritos",
                    )
                } else {
                    ("Favoritar", "Guardar o versículo do dia entre os favoritos")
                };
                if theme::botao_acao(ui, rotulo_fav, dica_fav, p.ink_soft, p).clicked() {
                    app.toggle_favorito(versiculo.id);
                }
                if theme::botao_acao(
                    ui,
                    "Compartilhar como imagem",
                    "Gerar o card PNG do versículo do dia",
                    p.ink_soft,
                    p,
                )
                .clicked()
                {
                    app.exportar_versiculo_dia_imagem();
                }
            });
        });
    });
    let fundo = ui.cursor().min.y;
    let altura = (fundo - topo - 4.0).max(0.0);
    ui.painter().rect_filled(
        egui::Rect::from_min_size(
            egui::pos2(esquerda + 2.0, topo + 2.0),
            egui::vec2(2.0, altura),
        ),
        0.0,
        p.gold,
    );
}

/// Saudação situada pelo horário local do leitor (#33). `chrono::Local`
/// resolve o fuso do sistema; ler `TZ` e assumir -3 estava errado em fusos
/// positivos e quando a variável não existe.
fn saudacao() -> &'static str {
    match Local::now().hour() {
        5..=11 => "Bom dia",
        12..=17 => "Boa tarde",
        18..=22 => "Boa noite",
        _ => "Boa madrugada",
    }
}
