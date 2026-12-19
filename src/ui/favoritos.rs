use eframe::egui;

use crate::app::{BibliaApp, Pagina};
use crate::data::models::Favorito;
use crate::i18n::pt;
use crate::theme;

// `ORDEM` antes era `thread_local!` (#55); agora vive em `BibliaApp::ui.favoritos_ordem`.

/// Ação adiada sobre um favorito (#58): aplicada após o loop de desenho.
enum AcaoFavorito {
    Cor(i64, Option<String>),
    TagAdd(i64, String),
    TagRemove(i64, String),
}

fn bolinha(ui: &mut egui::Ui, cor: egui::Color32) {
    let (rect, _) = ui.allocate_exact_size(egui::vec2(10.0, 10.0), egui::Sense::hover());
    ui.painter().circle_filled(rect.center(), 5.0, cor);
}

pub fn ui(ui: &mut egui::Ui, app: &mut BibliaApp) {
    let p = theme::palette(app.tema_efetivo());

    ui.add_space(24.0);
    ui.label(
        egui::RichText::new(pt::PAGINA_FAVORITOS)
            .size(24.0)
            .strong()
            .color(p.ink),
    );
    ui.label(
        egui::RichText::new(pt::OS_VERSICULOS_QUE_VOCE_GUARDOU)
            .size(13.0)
            .color(p.ink_soft),
    );
    ui.add_space(18.0);

    let fonte_campo = theme::font_id(app.familia_fonte, 14.0);
    ui.add_sized(
        [ui.available_width(), 36.0],
        egui::TextEdit::singleline(&mut app.favoritos_termo)
            .hint_text(egui::RichText::new(pt::BUSCAR_NOS_FAVORITOS).color(p.ink_soft))
            .background_color(p.surface)
            .font(fonte_campo),
    );

    let ordem = app.ui.favoritos_ordem;
    ui.add_space(10.0);
    ui.horizontal(|ui| {
        let rotulo = if ordem == 0 {
            "Ordenar: mais recentes"
        } else {
            "Ordenar: referência"
        };
        if ui.button(rotulo).clicked() {
            app.ui.favoritos_ordem = if ordem == 0 { 1 } else { 0 };
        }
        ui.label(
            egui::RichText::new(format!("{} guardados", app.favoritos.len()))
                .size(12.0)
                .color(p.ink_soft),
        );
    });
    ui.add_space(8.0);
    let tags_conhecidas = app.ui.tags_disponiveis.clone();
    let mut filtro_cor = app.ui.favoritos_cor.clone();
    let mut filtro_tag = app.ui.favoritos_tag.clone();
    ui.horizontal_wrapped(|ui| {
        ui.label(
            egui::RichText::new(pt::MARCADOR)
                .size(12.0)
                .color(p.ink_soft),
        );
        let texto_cor = match filtro_cor.as_deref() {
            None => "Todas as cores".to_owned(),
            Some("sem-cor") => "Sem marcador".to_owned(),
            Some(c) => theme::rotulo_marcador(c).unwrap_or(c).to_owned(),
        };
        egui::ComboBox::from_id_salt("favoritos-cor")
            .selected_text(texto_cor)
            .show_ui(ui, |ui| {
                ui.selectable_value(&mut filtro_cor, None, "Todas as cores");
                ui.selectable_value(&mut filtro_cor, Some("sem-cor".to_owned()), "Sem marcador");
                for (slug, rotulo, cor) in theme::CORES_MARCADOR {
                    let ativo = filtro_cor.as_deref() == Some(slug);
                    if ui
                        .selectable_label(ativo, egui::RichText::new(rotulo).color(cor))
                        .clicked()
                    {
                        filtro_cor = if ativo { None } else { Some(slug.to_owned()) };
                    }
                }
            });

        ui.add_space(8.0);
        ui.label(egui::RichText::new(pt::TAG).size(12.0).color(p.ink_soft));
        let texto_tag = filtro_tag.as_deref().unwrap_or("Todas as tags");
        egui::ComboBox::from_id_salt("favoritos-tag")
            .selected_text(texto_tag)
            .show_ui(ui, |ui| {
                ui.selectable_value(&mut filtro_tag, None, "Todas as tags");
                for tag in &tags_conhecidas {
                    let ativo = filtro_tag.as_deref() == Some(tag.as_str());
                    if ui.selectable_label(ativo, tag).clicked() {
                        filtro_tag = if ativo { None } else { Some(tag.clone()) };
                    }
                }
            });
    });
    if filtro_cor != app.ui.favoritos_cor || filtro_tag != app.ui.favoritos_tag {
        app.ui.favoritos_cor = filtro_cor.clone();
        app.ui.favoritos_tag = filtro_tag.clone();
    }

    ui.add_space(12.0);
    ui.separator();
    ui.add_space(12.0);

    // #60 `normalizar` consistente (minúsculas sem diacríticos), não só lowercase.
    let termo = crate::util::normalizar(app.favoritos_termo.trim());
    let mut itens: Vec<Favorito> = app
        .favoritos
        .iter()
        .filter(|f| {
            termo.is_empty()
                || crate::util::normalizar(&f.texto).contains(termo.as_str())
                || crate::util::normalizar(&f.livro_nome).contains(termo.as_str())
                || crate::util::normalizar(&crate::util::referencia(
                    &f.abreviacao,
                    f.capitulo,
                    f.versiculo_numero,
                ))
                .contains(termo.as_str())
        })
        .filter(|f| match app.ui.favoritos_cor.as_deref() {
            None => true,
            Some("sem-cor") => f.cor.is_none(),
            Some(c) => f.cor.as_deref() == Some(c),
        })
        .filter(|f| {
            app.ui
                .favoritos_tag
                .as_deref()
                .is_none_or(|t| f.tags.iter().any(|x| x.eq_ignore_ascii_case(t)))
        })
        .cloned()
        .collect();
    if ordem == 0 {
        itens.sort_by(|a, b| b.criado_em.cmp(&a.criado_em));
    } else {
        itens.sort_by(|a, b| {
            (&a.livro_nome, a.capitulo, a.versiculo_numero).cmp(&(
                &b.livro_nome,
                b.capitulo,
                b.versiculo_numero,
            ))
        });
    }

    if itens.is_empty() {
        if app.favoritos.is_empty() {
            ui.label(
                egui::RichText::new(
                    "Nenhum favorito ainda. Toque no coração ao lado de um versículo para guardá-lo aqui.",
                )
                .size(13.0)
                .color(p.ink_soft),
            );
            ui.add_space(10.0);
            if theme::botao_primario(ui, "Abrir a Bíblia", &p).clicked() {
                app.navegar(Pagina::Biblia);
            }
        } else {
            ui.label(
                egui::RichText::new(pt::NENHUM_FAVORITO_NA_BUSCA_OU_FILTROS)
                    .size(13.0)
                    .color(p.ink_soft),
            );
        }
        ui.add_space(24.0);
        return;
    }

    let corpo = egui::FontId::new(
        app.tamanho_fonte.px() + 2.0,
        egui::FontFamily::Name(theme::ESCRITURA.into()),
    );
    let mut acao: Option<AcaoFavorito> = None;
    for f in &itens {
        let id = f.versiculo_id;
        let referencia = crate::util::referencia(&f.abreviacao, f.capitulo, f.versiculo_numero);
        let texto = f.texto.clone();
        let quando = crate::util::data_relativa(&f.criado_em);

        ui.horizontal_wrapped(|ui| {
            ui.label(
                egui::RichText::new(referencia)
                    .size(13.0)
                    .strong()
                    .color(p.gold),
            );
            if let Some(cor) = f.cor.as_deref().and_then(theme::cor_marcador) {
                bolinha(ui, cor);
            }
            for tag in &f.tags {
                ui.label(
                    egui::RichText::new(format!("#{tag}"))
                        .size(11.0)
                        .color(p.ink_soft),
                );
                if ui.small_button("x").clicked() {
                    acao = Some(AcaoFavorito::TagRemove(id, tag.clone()));
                }
            }
        });
        ui.label(egui::RichText::new(texto).font(corpo.clone()).color(p.ink));
        ui.horizontal_wrapped(|ui| {
            ui.label(
                egui::RichText::new(pt::MARCADOR_DOIS_PONTOS)
                    .size(11.0)
                    .color(p.ink_soft),
            );
            for (slug, rotulo, cor) in theme::CORES_MARCADOR {
                let ativa = f.cor.as_deref() == Some(slug);
                let (rect, resp) =
                    ui.allocate_exact_size(egui::vec2(22.0, 22.0), egui::Sense::click());
                ui.painter().rect_filled(rect, 4.0, cor);
                if ativa {
                    ui.painter().rect_stroke(
                        rect,
                        4.0,
                        egui::Stroke::new(2.0_f32, p.ink),
                        egui::StrokeKind::Inside,
                    );
                }
                if resp.on_hover_text(rotulo).clicked() {
                    acao = Some(AcaoFavorito::Cor(
                        id,
                        if ativa { None } else { Some(slug.to_owned()) },
                    ));
                }
            }
            if f.cor.is_some() && ui.small_button("Limpar").clicked() {
                acao = Some(AcaoFavorito::Cor(id, None));
            }

            if app.ui.favorito_tag_edicao == Some(id) {
                let mut texto_tag = std::mem::take(&mut app.ui.favorito_tag_nova);
                let resp = ui.add(
                    egui::TextEdit::singleline(&mut texto_tag)
                        .hint_text(pt::NOVA_TAG)
                        .desired_width(130.0),
                );
                app.ui.favorito_tag_nova = texto_tag;
                let pode = !app.ui.favorito_tag_nova.trim().is_empty();
                let enter = resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                if ui
                    .add_enabled(pode, egui::Button::new(pt::ADICIONAR))
                    .clicked()
                    || (enter && pode)
                {
                    acao = Some(AcaoFavorito::TagAdd(
                        id,
                        app.ui.favorito_tag_nova.trim().to_owned(),
                    ));
                }
                if ui.button(pt::CANCELAR).clicked() {
                    app.ui.favorito_tag_edicao = None;
                    app.ui.favorito_tag_nova.clear();
                }
            } else if ui.small_button("+ tag").clicked() {
                app.ui.favorito_tag_edicao = Some(id);
                app.ui.favorito_tag_nova.clear();
            }
        });
        ui.horizontal(|ui| {
            ui.label(egui::RichText::new(quando).size(12.0).color(p.ink_soft));
            if ui.button(pt::LER).clicked() {
                app.abrir_versiculo(id);
            }
            if ui.button(pt::COPIAR).clicked() {
                app.copiar(id);
            }
            if ui.button(pt::REMOVER).clicked() {
                app.toggle_favorito(id);
                app.recarregar_colecoes_avisando();
            }
        });
        ui.add_space(8.0);
        ui.separator();
        ui.add_space(12.0);
    }

    match acao {
        Some(AcaoFavorito::Cor(id, cor)) => app.definir_cor_favorito(id, cor.as_deref()),
        Some(AcaoFavorito::TagAdd(id, tag)) => {
            app.adicionar_tag_favorito(id, &tag);
            app.ui.favorito_tag_edicao = None;
            app.ui.favorito_tag_nova.clear();
        }
        Some(AcaoFavorito::TagRemove(id, tag)) => app.remover_tag_favorito(id, &tag),
        None => {}
    }
    ui.add_space(24.0);
}
