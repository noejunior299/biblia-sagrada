use eframe::egui;

use crate::app::{BibliaApp, Pagina};
use crate::theme::{self, Palette};

/// Conteúdo do painel lateral de 220 px (o painel é criado pelo chamador).
pub fn ui(ui: &mut egui::Ui, app: &mut BibliaApp) {
    let p = theme::palette(app.tema_efetivo());

    ui.add_space(22.0);
    ui.horizontal(|ui| {
        // Emblema tipográfico: uma letra dentro de um filete dourado.
        let (emblema, _) = ui.allocate_exact_size(egui::vec2(26.0, 26.0), egui::Sense::hover());
        ui.painter().rect_stroke(
            emblema,
            0.0,
            egui::Stroke::new(1.0_f32, p.gold),
            egui::StrokeKind::Inside,
        );
        ui.painter().text(
            emblema.center(),
            egui::Align2::CENTER_CENTER,
            "B",
            egui::FontId::new(16.0, egui::FontFamily::Name(theme::ESCRITURA.into())),
            p.gold,
        );
        ui.add_space(10.0);
        ui.vertical(|ui| {
            ui.label(
                egui::RichText::new("Bíblia Sagrada")
                    .size(15.0)
                    .strong()
                    .color(p.ink),
            );
            ui.label(
                egui::RichText::new("Leitura e oração")
                    .size(12.0)
                    .color(p.ink_soft),
            );
        });
    });

    ui.add_space(20.0);
    ui.separator();
    ui.add_space(12.0);

    // Rótulos textuais: a fonte embutida não cobre glifos de ícones e um
    // caractere ausente apareceria como "?" na interface.
    for (nome, pagina) in [
        ("Início", Pagina::Inicio),
        ("Bíblia", Pagina::Biblia),
        ("Buscar", Pagina::Busca),
        ("Favoritos", Pagina::Favoritos),
        ("Planos", Pagina::Planos),
        ("Anotações", Pagina::Anotacoes),
        ("Histórico", Pagina::Historico),
        ("Configurações", Pagina::Configuracoes),
    ] {
        let ativo = std::mem::discriminant(&app.pagina) == std::mem::discriminant(&pagina);
        item(ui, app, &p, nome, pagina, ativo);
        ui.add_space(3.0);
    }

    let restante = ui.available_size().y.max(0.0);
    ui.allocate_space(egui::vec2(0.0, restante));
    ui.separator();
    ui.add_space(10.0);
    ui.label(
        egui::RichText::new("Bíblia King James")
            .size(12.0)
            .color(p.ink_soft),
    );
    ui.label(
        egui::RichText::new("Versão em Português")
            .size(12.0)
            .color(p.ink_soft),
    );
    ui.add_space(12.0);

    // O painel é ocultado pelo App quando recolhido; a reabertura fica no
    // menu Visualizar. Aqui o gesto de recolher tem alvo confortável e dica.
    let recolher = ui.add_sized(
        [ui.available_width(), theme::ALVO_MINIMO],
        egui::Button::new(
            egui::RichText::new("Recolher menu")
                .size(12.0)
                .color(p.ink_soft),
        ),
    );
    if recolher
        .on_hover_text("Ocultar o menu para dar mais espaço à leitura")
        .clicked()
    {
        app.toggle_sidebar();
    }
    ui.add_space(18.0);
}

fn item(
    ui: &mut egui::Ui,
    app: &mut BibliaApp,
    p: &Palette,
    nome: &str,
    pagina: Pagina,
    ativo: bool,
) {
    ui.horizontal(|ui| {
        let (indicador, _) = ui.allocate_exact_size(egui::vec2(3.0, 30.0), egui::Sense::hover());
        if ativo {
            ui.painter().rect_filled(indicador, 0.0, p.gold);
        }
        let cor = if ativo { p.gold } else { p.ink_soft };
        let rotulo = nome.to_owned();
        let botao = egui::Button::new(egui::RichText::new(rotulo).color(cor))
            .fill(if ativo { p.gold_wash } else { p.surface })
            .frame(false)
            .min_size(egui::vec2(theme::ALVO_MINIMO, theme::ALVO_MINIMO));
        let resposta = ui.add_sized([ui.available_width(), 30.0], botao);
        theme::foco_visivel(ui, &resposta, p);
        if resposta.clicked() {
            app.navegar(pagina);
        }
    });
}
