use eframe::egui;

use crate::app::{BibliaApp, Pagina};
use crate::theme::{self, Palette};

pub fn ui(ui: &mut egui::Ui, app: &mut BibliaApp) {
    let p = theme::palette(app.tema);

    ui.add_space(28.0);
    ui.label(
        egui::RichText::new(saudacao())
            .size(26.0)
            .strong()
            .color(p.ink),
    );
    ui.label(
        egui::RichText::new("Que a palavra de Deus ilumine o seu dia.")
            .size(14.0)
            .color(p.ink_soft),
    );
    ui.add_space(26.0);

    versiculo_do_dia(ui, app, &p);

    let historico = app.db.historico().unwrap_or_default();
    let favoritos = app.db.favoritos().unwrap_or_default();
    let anotacoes = app.db.anotacoes().unwrap_or_default();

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
            if ui.button("Continuar leitura").clicked() {
                app.ir_para(h.livro_id, h.capitulo, None);
            }
        }
        None => {
            ui.label(
                egui::RichText::new("Sua leitura aparece aqui assim que você abrir um capítulo.")
                    .size(13.0)
                    .color(p.ink_soft),
            );
            ui.add_space(6.0);
            if ui.button("Abrir a Bíblia").clicked() {
                app.navegar(Pagina::Biblia);
            }
        }
    }

    ui.add_space(28.0);
    titulo(ui, "Leitura recente", &p);
    if historico.len() > 1 {
        for h in historico.iter().skip(1).take(4) {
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
    } else {
        ui.label(egui::RichText::new("Nenhuma leitura recente ainda.").color(p.ink_soft));
    }

    ui.add_space(28.0);
    titulo(ui, "Versículos visitados", &p);
    let versiculos_visitados = app.db.historico_versiculos().unwrap_or_default();
    if versiculos_visitados.is_empty() {
        ui.label(
            egui::RichText::new(
                "Nenhum versículo visitado ainda. Abra um versículo pela busca ou pela leitura.",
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
                ui.label(egui::RichText::new(quando).size(11.0).color(p.ink_soft));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui
                        .button(egui::RichText::new("Abrir").color(p.ink))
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

    ui.add_space(28.0);
    titulo(ui, "Favoritos recentes", &p);
    if favoritos.is_empty() {
        ui.label(
            egui::RichText::new("Nenhum favorito ainda. Toque no coração ao lado de um versículo.")
                .size(13.0)
                .color(p.ink_soft),
        );
    } else {
        for f in favoritos.iter().take(3) {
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
                if ui.button("Ler").clicked() {
                    app.abrir_versiculo(f.versiculo_id);
                }
            });
        }
    }

    ui.add_space(28.0);
    titulo(ui, "Anotações recentes", &p);
    if anotacoes.is_empty() {
        ui.label(
            egui::RichText::new(
                "Nenhuma anotação ainda. Escreva o que um versículo desperta em você.",
            )
            .size(13.0)
            .color(p.ink_soft),
        );
    } else {
        for a in anotacoes.iter().take(3) {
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
                if ui.button("Abrir").clicked() {
                    app.editar_anotacao(a.versiculo_id, Some(a.id));
                }
            });
        }
    }

    ui.add_space(28.0);
    titulo(ui, "Ações rápidas", &p);
    ui.horizontal_wrapped(|ui| {
        if ui.button("Continuar leitura").clicked() {
            match historico.first() {
                Some(h) => app.ir_para(h.livro_id, h.capitulo, None),
                None => {
                    app.navegar(Pagina::Biblia);
                    app.set_status("Abra um capítulo para retomar sua leitura.");
                }
            }
        }
        if ui.button("Buscar versículo").clicked() {
            app.navegar(Pagina::Busca);
        }
        if ui.button("Ver favoritos").clicked() {
            app.navegar(Pagina::Favoritos);
        }
        if ui.button("Nova anotação").clicked() {
            app.navegar(Pagina::Biblia);
            app.set_status("Escolha um versículo e use o botão Anotar na leitura.");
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

fn versiculo_do_dia(ui: &mut egui::Ui, app: &mut BibliaApp, p: &Palette) {
    let Ok(Some((versiculo, nome_livro))) = app.db.versiculo_dia() else {
        return;
    };
    let abreviacao = app
        .livros
        .iter()
        .find(|l| l.id == versiculo.livro_id)
        .map(|l| l.abreviacao.clone())
        .unwrap_or(nome_livro);
    let referencia = crate::util::referencia(&abreviacao, versiculo.capitulo, versiculo.numero);
    let id = versiculo.id;

    let topo = ui.cursor().min.y;
    let esquerda = ui.cursor().min.x;
    ui.horizontal(|ui| {
        ui.add_space(16.0);
        ui.vertical(|ui| {
            ui.label(
                egui::RichText::new("Versículo do dia")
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
                app.abrir_versiculo(id);
            }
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

/// Saudação situada pelo horário. O relógio do sistema é UTC; ajuste para o fuso
/// mais provável do leitor (pt-BR), com pequenos ajustes para fusos conhecidos.
fn saudacao() -> &'static str {
    let segundos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0);
    let fuso = match std::env::var("TZ") {
        Ok(z) if z.contains("Manaus") || z.contains("Cuiaba") => -4,
        Ok(z) if z.contains("Noronha") => -2,
        Ok(z) if z.contains("Lisboa") || z.contains("Portugal") => 1,
        Ok(z) if z.contains("UTC") || z.contains("GMT") || z.is_empty() => 0,
        _ => -3,
    };
    let hora = (segundos.div_euclid(3600) + fuso).rem_euclid(24);
    match hora {
        5..=11 => "Bom dia",
        12..=17 => "Boa tarde",
        18..=22 => "Boa noite",
        _ => "Boa madrugada",
    }
}
