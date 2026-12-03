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
    let cfg = app.db.configuracoes().unwrap_or_default();
    let mut notificacao = cfg.notificacao_versiculo_dia;
    if ui
        .checkbox(&mut notificacao, "Avisar o versículo do dia ao abrir")
        .clicked()
    {
        let _ = app
            .db
            .set_configuracao("notificacao_versiculo_dia", &notificacao.to_string());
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
        let _ = app
            .db
            .set_configuracao("backup_automatico", &backup.to_string());
        if backup {
            match app.db.fazer_backup_automatico() {
                Ok(Some(caminho)) => {
                    app.set_status(format!("Backup criado em {}", caminho.display()))
                }
                Ok(None) => app.set_status("Backup não disponível para este banco."),
                Err(e) => app.set_status(format!("Não foi possível criar o backup: {}", e)),
            }
        }
    }
    if ui.button("Fazer backup agora").clicked() {
        match app.db.fazer_backup_automatico() {
            Ok(Some(caminho)) => app.set_status(format!("Backup criado em {}", caminho.display())),
            Ok(None) => app.set_status("Backup não disponível para este banco."),
            Err(e) => app.set_status(format!("Não foi possível criar o backup: {}", e)),
        }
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
                let _ = app.db.set_configuracao("formato_exportacao", chave);
            }
        }
    });
    if ui.button("Exportar meus dados").clicked() {
        let caminho = caminho_exportacao();
        if let Some(pai) = caminho.parent() {
            let _ = std::fs::create_dir_all(pai);
        }
        let formato = app
            .db
            .configuracoes()
            .map(|c| c.formato_exportacao)
            .unwrap_or_else(|_| "json".to_string());
        let destino = match formato.as_str() {
            "txt" => caminho.with_extension("txt"),
            "pdf" => caminho.with_extension("pdf"),
            _ => caminho.with_extension("json"),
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
    let stats = app.db.estatisticas().unwrap_or_default();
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

fn caminho_exportacao() -> std::path::PathBuf {
    let casa = std::env::var("HOME")
        .or_else(|_| std::env::var("USERPROFILE"))
        .unwrap_or_else(|_| ".".to_string());
    std::path::PathBuf::from(casa)
        .join("Documents")
        .join("biblia-sagrada-export.json")
}
