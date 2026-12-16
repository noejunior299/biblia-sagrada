use eframe::egui;

use crate::app::BibliaApp;
use crate::data::models::{FamiliaFonte, TamanhoFonte, Tema};
use crate::theme::{self, Palette};

pub fn ui(ui: &mut egui::Ui, app: &mut BibliaApp) {
    let p = theme::palette(app.tema_efetivo());

    ui.add_space(24.0);
    ui.label(
        egui::RichText::new("Configurações")
            .size(24.0)
            .strong()
            .color(p.ink),
    );
    ui.label(
        egui::RichText::new("As mudanças são aplicadas imediatamente.")
            .size(13.0)
            .color(p.ink_soft),
    );
    ui.add_space(26.0);

    secao(ui, "Aparência", &p);
    ui.horizontal_wrapped(|ui| {
        for (tema, nome) in [
            (Tema::Claro, "Claro"),
            (Tema::Escuro, "Escuro"),
            (Tema::Sistema, "Sistema"),
            (Tema::AltoContraste, "Alto contraste"),
            (Tema::Vidro, "Vidro líquido"),
        ] {
            let ativo = app.tema == tema;
            let botao = egui::Button::new(egui::RichText::new(nome).color(if ativo {
                p.gold
            } else {
                p.ink
            }))
            .fill(if ativo { p.gold_wash } else { p.surface });
            if ui.add(botao).clicked() {
                app.set_tema(tema);
            }
        }
    });

    // ---- Acessibilidade (#61 WCAG) ----
    ui.add_space(26.0);
    secao(ui, "Acessibilidade", &p);
    let mut reduce_motion = app.reduce_motion;
    if ui
        .checkbox(&mut reduce_motion, "Reduzir movimento (reduce motion)")
        .clicked()
    {
        app.set_reduce_motion(reduce_motion);
    }
    ui.label(
        egui::RichText::new("Escala global da interface")
            .size(12.0)
            .color(p.ink_soft),
    );
    ui.horizontal_wrapped(|ui| {
        if ui.button("Diminuir").clicked() {
            app.diminuir_escala_global();
        }
        ui.label(
            egui::RichText::new(format!("{:.0}%", app.escala_global * 100.0))
                .size(13.0)
                .color(p.ink),
        );
        if ui.button("Aumentar").clicked() {
            app.aumentar_escala_global();
        }
        if ui.button("100%").clicked() {
            app.resetar_escala_global();
        }
        // WCAG 1.4.4: escala de texto/UI até pelo menos 200%.
        if ui.button("200%").clicked() {
            app.set_escala_global(2.0);
        }
    });
    ui.add_space(8.0);
    ui.label(
        egui::RichText::new("Atalhos de leitura (capítulo anterior/próximo)")
            .size(12.0)
            .color(p.ink_soft),
    );
    if app.ui.atalho_proximo_texto.is_empty() {
        app.ui.atalho_proximo_texto = app.atalho_proximo_capitulo.name().to_string();
    }
    if app.ui.atalho_anterior_texto.is_empty() {
        app.ui.atalho_anterior_texto = app.atalho_capitulo_anterior.name().to_string();
    }
    ui.horizontal_wrapped(|ui| {
        ui.label("Próximo");
        ui.add(
            egui::TextEdit::singleline(&mut app.ui.atalho_proximo_texto)
                .desired_width(80.0)
                .hint_text("ex.: Right, N"),
        );
        ui.label("Anterior");
        ui.add(
            egui::TextEdit::singleline(&mut app.ui.atalho_anterior_texto)
                .desired_width(80.0)
                .hint_text("ex.: Left, P"),
        );
        if ui.button("Salvar atalhos").clicked() {
            let proximo = app.ui.atalho_proximo_texto.clone();
            let anterior = app.ui.atalho_anterior_texto.clone();
            if let Err(msg) = app.set_atalhos_leitura(&proximo, &anterior) {
                app.set_status(msg);
            }
        }
    });
    // #138: aviso imediato quando os dois campos são a mesma tecla (salvar
    // também rejeita em `set_atalhos_leitura`, mas o aviso aparece já ao digitar).
    if let (Some(prox), Some(ant)) = (
        egui::Key::from_name(app.ui.atalho_proximo_texto.trim()),
        egui::Key::from_name(app.ui.atalho_anterior_texto.trim()),
    ) {
        if prox == ant {
            ui.label(
                egui::RichText::new("As teclas de próximo e anterior precisam ser diferentes.")
                    .size(12.0)
                    .color(p.wine),
            );
        }
    }
    ui.label(
        egui::RichText::new(
            "Atalhos de teclado documentados em Ajuda → Atalhos. Navegação completa por Tab.",
        )
        .size(11.0)
        .color(p.ink_soft),
    );

    ui.add_space(26.0);
    secao(ui, "Leitura", &p);
    ui.label(
        egui::RichText::new("Tamanho do texto")
            .size(12.0)
            .color(p.ink_soft),
    );
    ui.horizontal_wrapped(|ui| {
        for (px, tamanho) in [
            (14.0, TamanhoFonte::Pequena),
            (16.0, TamanhoFonte::Media),
            (18.0, TamanhoFonte::Grande),
            (20.0, TamanhoFonte::ExtraGrande),
        ] {
            let ativo = (app.tamanho_fonte.px() - px).abs() < 0.5;
            let rotulo = format!("{} px", px as i32);
            let botao = egui::Button::new(egui::RichText::new(rotulo).color(if ativo {
                p.gold
            } else {
                p.ink
            }))
            .fill(if ativo { p.gold_wash } else { p.surface });
            if ui.add(botao).clicked() {
                app.set_tamanho(tamanho);
            }
        }
    });

    ui.add_space(12.0);
    ui.label(
        egui::RichText::new("Família da fonte")
            .size(12.0)
            .color(p.ink_soft),
    );
    ui.horizontal_wrapped(|ui| {
        for (familia, nome) in [
            (FamiliaFonte::Serif, "Serif"),
            (FamiliaFonte::Sans, "Sans"),
            (FamiliaFonte::Mono, "Mono"),
        ] {
            let ativo = app.familia_fonte == familia;
            let botao = egui::Button::new(egui::RichText::new(nome).color(if ativo {
                p.gold
            } else {
                p.ink
            }))
            .fill(if ativo { p.gold_wash } else { p.surface });
            if ui.add(botao).clicked() {
                app.set_familia(familia);
            }
        }
    });

    ui.add_space(12.0);
    let mut numeros = app.mostrar_numeros;
    if ui
        .checkbox(&mut numeros, "Mostrar números dos versículos")
        .clicked()
    {
        app.set_numeros(numeros);
    }

    ui.add_space(12.0);
    // #53: `configuracoes` não é `unwrap_or_default()`. Em falha, avisamos e
    // usamos os valores já em memória no app (não defaults silenciosos).
    // #127: cacheado no estado; invalidado ao salvar preferência.
    let cfg = match app.dados_em_cache("configuracoes", |db| db.configuracoes()) {
        Ok(cfg) => cfg,
        Err(erro) => {
            app.set_status(format!(
                "Não foi possível ler as configurações salvas: {erro}."
            ));
            theme::aviso_erro(ui, &format!("Configurações indisponíveis: {erro}"));
            crate::data::models::Configuracoes::default()
        }
    };
    let mut notificacao = cfg.notificacao_versiculo_dia;
    if ui
        .checkbox(&mut notificacao, "Avisar o versículo do dia ao abrir")
        .clicked()
    {
        // `set_configuracao` tratado, nunca `let _ = Result` (#53).
        if let Err(erro) = app.db.set_configuracao(
            crate::data::models::chaves_config::NOTIFICACAO_VERSICULO_DIA,
            &notificacao.to_string(),
        ) {
            app.set_status(format!("Não foi possível salvar a preferência: {erro}."));
        }
    }
    let mut notificacao_plano = cfg.notificacao_plano;
    if ui
        .checkbox(
            &mut notificacao_plano,
            "Avisar os capítulos do plano ao abrir",
        )
        .clicked()
    {
        if let Err(erro) = app.db.set_configuracao(
            crate::data::models::chaves_config::NOTIFICACAO_PLANO,
            &notificacao_plano.to_string(),
        ) {
            app.set_status(format!("Não foi possível salvar a preferência: {erro}."));
        }
    }
    if ui.button("Testar notificação").clicked() {
        app.testar_notificacao();
    }
    ui.label(
        egui::RichText::new("Tradução ativa: King James em Português (KJA)")
            .size(12.0)
            .color(p.gold),
    );
    ui.add_enabled(false, egui::Button::new("Outras traduções não incluídas"))
        .on_hover_text("ARC e NVI não estão embutidas nesta versão do aplicativo.");

    ui.add_space(26.0);
    secao(ui, "Dados", &p);
    let mut backup = cfg.backup_automatico;
    if ui
        .checkbox(&mut backup, "Backup automático do banco")
        .clicked()
    {
        // `set_configuracao` tratado, nunca `let _ = Result` (#53).
        match app.db.set_configuracao(
            crate::data::models::chaves_config::BACKUP_AUTOMATICO,
            &backup.to_string(),
        ) {
            Ok(()) => app.invalidar_cache_dados(),
            Err(erro) => app.set_status(format!("Não foi possível salvar a preferência: {erro}.")),
        }
        if backup {
            match app.db.fazer_backup_automatico() {
                Ok(Some(caminho)) => {
                    app.invalidar_cache_dados();
                    app.set_status(format!("Backup criado em {}", caminho.display()));
                }
                Ok(None) => app.set_status("Backup não disponível para este banco."),
                Err(e) => app.set_status(format!("Não foi possível criar o backup: {}", e)),
            }
        }
    }
    if ui.button("Fazer backup agora").clicked() {
        match app.db.fazer_backup_automatico() {
            Ok(Some(caminho)) => {
                app.invalidar_cache_dados();
                app.set_status(format!("Backup criado em {}", caminho.display()));
            }
            Ok(None) => app.set_status("Backup não disponível para este banco."),
            Err(e) => app.set_status(format!("Não foi possível criar o backup: {}", e)),
        }
    }

    // #146: restaurar a partir de um backup já existente (o mais novo primeiro).
    secao(ui, "Restaurar backup", &p);
    let backups = match app.dados_em_cache("backups_lista", |db| db.listar_backups()) {
        Ok(v) => v,
        Err(erro) => {
            theme::aviso_erro(ui, &format!("Não foi possível listar os backups: {erro}"));
            Vec::new()
        }
    };
    if backups.is_empty() {
        ui.label(
            egui::RichText::new("Nenhum backup encontrado ainda. Backups automáticos são criados na abertura do app.")
                .size(12.0)
                .color(p.ink_soft),
        );
    } else {
        for backup in backups.iter().rev().take(5) {
            let nome = backup
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_else(|| backup.display().to_string());
            ui.horizontal(|ui| {
                ui.label(egui::RichText::new(nome).size(12.0).color(p.ink));
                if app.ui.confirmar_restauracao.as_deref() == Some(backup.as_path()) {
                    if theme::botao_acao(
                        ui,
                        "Confirmar restauração",
                        "Substituir os dados atuais pelo backup (um backup do estado atual é criado antes)",
                        p.wine,
                        &p,
                    )
                    .clicked()
                    {
                        let escolhido = backup.clone();
                        app.ui.confirmar_restauracao = None;
                        app.restaura_backup(&escolhido);
                    }
                    if ui.button("Cancelar").clicked() {
                        app.ui.confirmar_restauracao = None;
                    }
                } else if ui.button("Restaurar…").clicked() {
                    app.ui.confirmar_restauracao = Some(backup.clone());
                }
            });
        }
        ui.label(
            egui::RichText::new("Restaurar volta favoritos, anotações, planos e configurações ao estado do backup. Um backup do estado atual é criado antes.")
                .size(11.0)
                .color(p.ink_soft),
        );
    }

    ui.add_space(8.0);
    ui.label(
        egui::RichText::new("Formato da exportação")
            .size(12.0)
            .color(p.ink_soft),
    );
    let formato_atual = cfg.formato_exportacao.clone();
    ui.horizontal_wrapped(|ui| {
        for (chave, nome) in [("json", "JSON"), ("txt", "TXT"), ("pdf", "PDF")] {
            let ativo = formato_atual == chave;
            let botao = egui::Button::new(egui::RichText::new(nome).color(if ativo {
                p.gold
            } else {
                p.ink
            }))
            .fill(if ativo { p.gold_wash } else { p.surface });
            if ui.add(botao).clicked() {
                // `set_configuracao` tratado, nunca `let _ = Result` (#53).
                match app.db.set_configuracao(
                    crate::data::models::chaves_config::FORMATO_EXPORTACAO,
                    chave,
                ) {
                    Ok(()) => app.invalidar_cache_dados(),
                    Err(erro) => {
                        app.set_status(format!("Não foi possível salvar o formato: {erro}."))
                    }
                }
            }
        }
    });
    if ui.button("Exportar meus dados").clicked() {
        // #53: `configuracoes` não é mascarado para "json" silenciosamente.
        let formato = match app.dados_em_cache("configuracoes", |db| db.configuracoes()) {
            Ok(c) => c.formato_exportacao,
            Err(erro) => {
                app.set_status(format!(
                    "Não foi possível ler o formato de exportação: {erro}. Exportando como JSON."
                ));
                "json".to_string()
            }
        };
        // #147: destino/nome escolhidos no diálogo nativo (nada sobrescrito às cegas).
        let (extensao, rotulo) = match formato.as_str() {
            "txt" => ("txt", "Texto (TXT)"),
            "pdf" => ("pdf", "PDF"),
            _ => ("json", "JSON"),
        };
        let Some(destino) = crate::app::dialogo_salvar_exportacao(extensao, rotulo) else {
            app.set_status("Exportação cancelada.");
            return;
        };
        let resultado = match formato.as_str() {
            "txt" => app.db.exportar_txt(&destino),
            "pdf" => app.db.exportar_pdf(&destino),
            _ => app.db.exportar(&destino),
        };
        match resultado {
            Ok(()) => app.set_status(format!("Dados exportados para {}", destino.display())),
            Err(e) => app.set_status(format!("Não foi possível exportar os dados: {}", e)),
        }
    }
    ui.label(
        egui::RichText::new("Favoritos, anotações e preferências no formato escolhido.")
            .size(12.0)
            .color(p.ink_soft),
    );

    // ---- Tradução opcional (#191) e tempo de leitura (#180) ----
    ui.add_space(26.0);
    secao(ui, "Tradução e privacidade", &p);
    let versao_atual = match app.dados_em_cache("configuracoes", |db| db.configuracoes()) {
        Ok(c) => c.versao_biblia,
        Err(_) => crate::data::models::VERSAO_BIBLIA_PADRAO.to_string(),
    };
    let importadas = app.db.traducoes_importadas().unwrap_or_default();
    let rotulo_versao = if versao_atual == crate::data::models::VERSAO_BIBLIA_PADRAO {
        crate::i18n::pt::TRADUCAO_EMBUTIDA.to_string()
    } else {
        versao_atual.clone()
    };
    ui.horizontal_wrapped(|ui| {
        ui.label("Tradução da leitura");
        let mut escolher: Option<String> = None;
        egui::ComboBox::from_id_salt("versao-biblia")
            .selected_text(rotulo_versao)
            .show_ui(ui, |ui| {
                if ui
                    .selectable_label(
                        versao_atual == crate::data::models::VERSAO_BIBLIA_PADRAO,
                        crate::i18n::pt::TRADUCAO_EMBUTIDA,
                    )
                    .clicked()
                {
                    escolher = Some(crate::data::models::VERSAO_BIBLIA_PADRAO.to_string());
                }
                for t in &importadas {
                    if ui
                        .selectable_label(versao_atual == t.nome, &t.nome)
                        .clicked()
                    {
                        escolher = Some(t.nome.clone());
                    }
                }
            });
        if let Some(nome) = escolher {
            if nome != versao_atual {
                app.selecionar_traducao(&nome);
            }
        }
        if ui
            .add(
                egui::Button::new(crate::i18n::pt::IMPORTAR_PACOTE_TRADUCAO)
                    .min_size(egui::vec2(theme::ALVO_MINIMO, theme::ALVO_MINIMO)),
            )
            .clicked()
        {
            match crate::app::dialogo_abrir_pacote_traducao() {
                Some(caminho) => app.importar_pacote_traducao(&caminho),
                None => app.set_status("Importação de tradução cancelada."),
            }
        }
    });
    ui.label(
        egui::RichText::new(
            "Pacote local (JSON) com cobertura completa dos versículos; a embutida permanece o padrão.",
        )
        .size(12.0)
        .color(p.ink_soft),
    );
    ui.add_space(10.0);
    // #180: apagar o tempo de leitura (privacidade), com confirmação.
    if app.ui.confirmar_zerar_tempo {
        ui.label("Zerar todo o tempo de leitura registrado?");
        ui.horizontal_wrapped(|ui| {
            if ui.button(crate::i18n::pt::CANCELAR).clicked() {
                app.ui.confirmar_zerar_tempo = false;
            }
            if ui
                .add(
                    egui::Button::new(crate::i18n::pt::CONFIRMAR_ZERAR_TEMPO)
                        .min_size(egui::vec2(theme::ALVO_MINIMO, theme::ALVO_MINIMO)),
                )
                .clicked()
            {
                app.ui.confirmar_zerar_tempo = false;
                app.descartar_tempo_leitura();
            }
        });
    } else if ui
        .add(
            egui::Button::new(crate::i18n::pt::ZERAR_TEMPO_LEITURA)
                .min_size(egui::vec2(theme::ALVO_MINIMO, theme::ALVO_MINIMO)),
        )
        .clicked()
    {
        app.ui.confirmar_zerar_tempo = true;
    }

    ui.add_space(26.0);
    secao(ui, "Sobre", &p);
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
    ui.label(
        egui::RichText::new("Tudo fica neste computador, disponível sem conexão.")
            .size(12.0)
            .color(p.ink_soft),
    );

    ui.add_space(12.0);
    ui.separator();
    ui.add_space(10.0);
    // #53: `estatisticas` não é `unwrap_or_default()`. Em falha, avisamos;
    // não mostramos zeros como se não houvesse dados.
    let stats = match app.dados_em_cache("estatisticas", |db| db.estatisticas()) {
        Ok(stats) => stats,
        Err(erro) => {
            app.set_status(format!("Não foi possível ler as estatísticas: {erro}."));
            theme::aviso_erro(ui, &format!("Estatísticas indisponíveis: {erro}"));
            crate::data::models::Estatisticas::default()
        }
    };
    let ultimo = stats
        .ultimo_acesso
        .as_deref()
        .map(crate::util::data_relativa)
        .unwrap_or_else(|| "ainda sem leitura".to_string());
    theme::linha(
        ui,
        "Favoritos guardados",
        &stats.total_favoritos.to_string(),
        &p,
    );
    theme::linha(
        ui,
        "Anotações escritas",
        &stats.total_anotacoes.to_string(),
        &p,
    );
    theme::linha(
        ui,
        "Capítulos visitados",
        &stats.capitulos_visitados.to_string(),
        &p,
    );
    theme::linha(ui, "Última leitura", &ultimo, &p);

    ui.add_space(14.0);
    ui.horizontal_wrapped(|ui| {
        if ui.button("Sobre este aplicativo").clicked() {
            app.sobre = true;
        }
        if ui.button("Atalhos de teclado").clicked() {
            app.atalhos = true;
        }
    });
    ui.add_space(28.0);
}

fn secao(ui: &mut egui::Ui, titulo: &str, p: &Palette) {
    ui.label(egui::RichText::new(titulo).size(16.0).strong().color(p.ink));
    ui.add_space(8.0);
}
