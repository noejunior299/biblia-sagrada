use eframe::egui;

use crate::app::BibliaApp;
use crate::data::models::{FamiliaFonte, TamanhoFonte, Tema};
use crate::theme::{self, Palette};

pub fn ui(ui: &mut egui::Ui, app: &mut BibliaApp) {
    let p = theme::palette(app.tema);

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

    ui.add_space(26.0);
    secao(ui, "Dados", &p);
    if ui.button("Exportar meus dados").clicked() {
        let caminho = caminho_exportacao();
        if let Some(pai) = caminho.parent() {
            let _ = std::fs::create_dir_all(pai);
        }
        match app.db.exportar(&caminho) {
            Ok(()) => app.set_status(format!("Dados exportados para {}", caminho.display())),
            Err(e) => app.set_status(format!("Não foi possível exportar os dados: {}", e)),
        }
    }
    ui.label(
        egui::RichText::new("Favoritos, anotações e preferências em um arquivo JSON.")
            .size(12.0)
            .color(p.ink_soft),
    );

    ui.add_space(26.0);
    secao(ui, "Sobre", &p);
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
