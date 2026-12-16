//! Design system da versão Rust: paleta derivada do ícone do aplicativo,
//! tipografia embutida e aplicação consistente no egui.

use crate::data::models::{FamiliaFonte, TamanhoFonte, Tema};
use eframe::egui::{
    self, Color32, FontData, FontDefinitions, FontFamily, FontId, Stroke, TextStyle, Visuals,
};

pub const ESCRITURA: &str = "escritura";
pub const UI_FONTE: &str = "ui";

const LITERATA: &[u8] = include_bytes!("../assets/fonts/Literata-Variable.ttf");
const SOURCE_SANS: &[u8] = include_bytes!("../assets/fonts/SourceSans3-Variable.ttf");

#[derive(Debug, Clone, Copy)]
pub struct Palette {
    pub paper: Color32,
    pub surface: Color32,
    pub ink: Color32,
    pub ink_soft: Color32,
    pub rule: Color32,
    pub gold: Color32,
    pub gold_wash: Color32,
    /// Ouro de hover (mais claro que `gold`).
    pub gold_forte: Color32,
    /// Ouro pressionado (mais escuro que `gold`).
    pub gold_pressionado: Color32,
    /// Texto sobre preenchimento dourado (botão primário).
    pub sobre_ouro: Color32,
    pub wine: Color32,
    /// Token do design system (verde-musgo): contraste AA testado nos temas;
    /// ainda sem uso direto na UI (#131).
    #[allow(dead_code)]
    pub moss: Color32,
    /// `true` apenas no tema Vidro líquido (#113): cantos amplos e camadas
    /// translúcidas sobre a base.
    pub vidro: bool,
}

const fn rgb(r: u8, g: u8, b: u8) -> Color32 {
    Color32::from_rgb(r, g, b)
}

/// Cores de marcador de favorito (#58): `(slug persistido, rótulo, cor)`.
pub const CORES_MARCADOR: [(&str, &str, Color32); 5] = [
    ("ouro", "Ouro", rgb(0xB8, 0x8A, 0x2E)),
    ("vinho", "Vinho", rgb(0x8A, 0x35, 0x35)),
    ("oliva", "Oliva", rgb(0x3F, 0x6B, 0x4A)),
    ("azul", "Azul", rgb(0x2F, 0x5A, 0x8A)),
    ("grafite", "Grafite", rgb(0x5A, 0x55, 0x50)),
];

/// Cor de exibição de um marcador pelo slug persistido; `None` se desconhecida.
pub fn cor_marcador(slug: &str) -> Option<Color32> {
    CORES_MARCADOR
        .iter()
        .find(|(s, _, _)| *s == slug)
        .map(|(_, _, c)| *c)
}

/// Rótulo em pt-BR de um marcador pelo slug persistido.
pub fn rotulo_marcador(slug: &str) -> Option<&'static str> {
    CORES_MARCADOR
        .iter()
        .find(|(s, _, _)| *s == slug)
        .map(|(_, r, _)| *r)
}

pub fn palette(tema: Tema) -> Palette {
    match tema {
        Tema::Claro => Palette {
            paper: rgb(0xF5, 0xF2, 0xEA),
            surface: rgb(0xFB, 0xF9, 0xF4),
            ink: rgb(0x1C, 0x19, 0x17),
            ink_soft: rgb(0x6B, 0x62, 0x56),
            rule: rgb(0x8A, 0x7E, 0x6B),
            // #61 WCAG AA: ouro escurecido para contraste ≥4.5 sobre `paper`.
            gold: rgb(0x7A, 0x5A, 0x28),
            gold_wash: rgb(0xEF, 0xE7, 0xD5),
            gold_forte: rgb(0x8C, 0x68, 0x30),
            gold_pressionado: rgb(0x66, 0x4A, 0x20),
            sobre_ouro: rgb(0xF5, 0xF2, 0xEA),
            wine: rgb(0x8A, 0x35, 0x35),
            moss: rgb(0x3F, 0x6B, 0x4A),
            vidro: false,
        },
        Tema::Escuro | Tema::Sistema => Palette {
            paper: rgb(0x19, 0x13, 0x10),
            surface: rgb(0x24, 0x1C, 0x18),
            ink: rgb(0xF1, 0xEA, 0xDF),
            ink_soft: rgb(0xB3, 0xA6, 0x97),
            rule: rgb(0x7E, 0x66, 0x57),
            gold: rgb(0xD4, 0xAF, 0x6A),
            gold_wash: rgb(0x3A, 0x2F, 0x21),
            gold_forte: rgb(0xE2, 0xC1, 0x83),
            gold_pressionado: rgb(0xBE, 0x9A, 0x55),
            sobre_ouro: rgb(0x19, 0x13, 0x10),
            wine: rgb(0xC9, 0x6C, 0x6C),
            moss: rgb(0x7F, 0xAE, 0x8A),
            vidro: false,
        },
        // WCAG alto contraste: texto puro sobre fundo puro, bordas explícitas.
        Tema::AltoContraste => Palette {
            paper: rgb(0xFF, 0xFF, 0xFF),
            surface: rgb(0xFF, 0xFF, 0xFF),
            ink: rgb(0x00, 0x00, 0x00),
            ink_soft: rgb(0x00, 0x00, 0x00),
            rule: rgb(0x00, 0x00, 0x00),
            gold: rgb(0x00, 0x00, 0x8B), // azul-marinho escuro ≥7:1 sobre branco
            gold_wash: rgb(0xFF, 0xFF, 0x00), // fundo de destaque; texto preto
            gold_forte: rgb(0x00, 0x00, 0xB0),
            gold_pressionado: rgb(0x00, 0x00, 0x66),
            sobre_ouro: rgb(0xFF, 0xFF, 0xFF),
            wine: rgb(0x8B, 0x00, 0x00), // vermelho escuro ≥7:1 sobre branco
            moss: rgb(0x00, 0x4D, 0x00), // verde escuro ≥7:1 sobre branco
            vidro: false,
        },
        // Vidro líquido (#113): base azul-tinta profunda; superfícies e
        // lavagens translúcidas (branco com alfa) criam as camadas de vidro
        // sobre os botões/popups. Texto claro mantém AA sobre a base.
        Tema::Vidro => Palette {
            paper: rgb(0x0D, 0x16, 0x24),
            surface: Color32::from_rgba_unmultiplied(0xFF, 0xFF, 0xFF, 30),
            ink: rgb(0xF2, 0xF5, 0xF9),
            ink_soft: rgb(0xB7, 0xC3, 0xD9),
            rule: Color32::from_rgba_unmultiplied(0xFF, 0xFF, 0xFF, 95),
            gold: rgb(0xE3, 0xB3, 0x4C),
            gold_wash: Color32::from_rgba_unmultiplied(0xFF, 0xFF, 0xFF, 24),
            gold_forte: rgb(0xF0, 0xC8, 0x6E),
            gold_pressionado: rgb(0xC8, 0x94, 0x34),
            sobre_ouro: rgb(0x0D, 0x16, 0x24),
            wine: rgb(0xE0, 0x8A, 0x8A),
            moss: rgb(0x8F, 0xC9, 0x9B),
            vidro: true,
        },
    }
}

/// Instala as fontes embutidas (OFL) uma vez, antes do primeiro frame.
pub fn install_fonts(ctx: &egui::Context) {
    let mut fonts = FontDefinitions::default();

    fonts.font_data.insert(
        "literata".to_owned(),
        FontData::from_static(LITERATA).into(),
    );
    fonts.font_data.insert(
        "source-sans".to_owned(),
        FontData::from_static(SOURCE_SANS).into(),
    );

    fonts.families.insert(
        FontFamily::Name(ESCRITURA.into()),
        vec!["literata".to_owned()],
    );
    fonts.families.insert(
        FontFamily::Name(UI_FONTE.into()),
        vec!["source-sans".to_owned()],
    );

    if let Some(proportional) = fonts.families.get_mut(&FontFamily::Proportional) {
        proportional.insert(0, "source-sans".to_owned());
    }

    ctx.set_fonts(fonts);
}

pub fn font_family(familia: FamiliaFonte) -> FontFamily {
    match familia {
        FamiliaFonte::Serif => FontFamily::Name(ESCRITURA.into()),
        FamiliaFonte::Sans => FontFamily::Name(UI_FONTE.into()),
        FamiliaFonte::Mono => FontFamily::Monospace,
    }
}

pub fn font_id(familia: FamiliaFonte, size: f32) -> FontId {
    FontId::new(size, font_family(familia))
}

pub fn escritura_font(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name(ESCRITURA.into()))
}

/// Menor alvo de clique/toque aceito no design system (px).
///
/// WCAG 2.2 — 2.5.8 (AA, alvo ≥24) e 2.5.5 (AAA, alvo ≥44). Issue #61 exige
/// `ALVO_MINIMO` ≥ 44 px; usamos 44 para folga também no toque.
pub const ALVO_MINIMO: f32 = 44.0;

/// Filete dourado de foco, desenhado por fora do widget.
///
/// O egui usa `widgets.active` para marcar o foco dos botões **com moldura**;
/// `Button::frame(false)` não desenha moldura alguma. Este desenho explicita
/// o mesmo filete nos controles sem moldura.
pub fn foco_visivel(ui: &egui::Ui, resposta: &egui::Response, p: &Palette) {
    if resposta.has_focus() {
        ui.painter().rect_stroke(
            resposta.rect.expand(2.0),
            egui::CornerRadius::same(4),
            Stroke::new(1.0_f32, p.gold),
            egui::StrokeKind::Outside,
        );
    }
}

/// Botão de ação discreto sobre o texto bíblico.
///
/// Usa palavras em vez de glifos de ícone (a fonte embutida não cobre esses
/// caracteres e eles apareceriam como "?"), no mínimo 24×24 px, com dica
/// explicativa e foco dourado mesmo sem moldura.
pub fn botao_acao(
    ui: &mut egui::Ui,
    rotulo: &str,
    dica: &str,
    cor: Color32,
    p: &Palette,
) -> egui::Response {
    let resposta = ui.add(
        egui::Button::new(egui::RichText::new(rotulo).size(12.0).color(cor))
            .frame(false)
            .min_size(egui::vec2(ALVO_MINIMO, ALVO_MINIMO)),
    );
    let resposta = resposta.on_hover_text(dica);
    foco_visivel(ui, &resposta, p);
    resposta
}

/// Botão da ação principal de uma tela: preenchido em ouro, texto de alto
/// contraste e estados hover/pressionado próprios.
///
/// Secundárias continuam usando `ui.button`/`Button::new`, que herdam o
/// visual suave global (cantos de 6 px, hover em `gold_wash`).
pub fn botao_primario(ui: &mut egui::Ui, rotulo: impl Into<String>, p: &Palette) -> egui::Response {
    let rotulo = rotulo.into();
    ui.scope(|ui| {
        let w = &mut ui.style_mut().visuals.widgets;
        w.inactive.bg_fill = p.gold;
        w.inactive.weak_bg_fill = p.gold;
        w.inactive.bg_stroke = Stroke::new(1.0_f32, p.gold);
        w.inactive.fg_stroke = Stroke::new(1.0_f32, p.sobre_ouro);
        w.hovered.bg_fill = p.gold_forte;
        w.hovered.weak_bg_fill = p.gold_forte;
        w.hovered.bg_stroke = Stroke::new(1.0_f32, p.gold_pressionado);
        w.hovered.fg_stroke = Stroke::new(1.0_f32, p.sobre_ouro);
        w.active.bg_fill = p.gold_pressionado;
        w.active.weak_bg_fill = p.gold_pressionado;
        w.active.bg_stroke = Stroke::new(1.0_f32, p.gold_pressionado);
        w.active.fg_stroke = Stroke::new(1.0_f32, p.sobre_ouro);
        // #189: alvo mínimo de toque também nos botões primários.
        ui.add(
            egui::Button::new(egui::RichText::new(rotulo).strong())
                .min_size(egui::vec2(ALVO_MINIMO, ALVO_MINIMO)),
        )
    })
    .inner
}

/// Aviso não-bloqueante de falha de dados (#53).
///
/// Usa `visuals.error_fg_color` (mapeado para a cor `wine` da paleta), não
/// esconde nem esvazia; mostra o que falhou. Não bloqueia a UI.
pub fn aviso_erro(ui: &mut egui::Ui, mensagem: &str) {
    let cor = ui.visuals().error_fg_color;
    ui.add_space(6.0);
    ui.label(egui::RichText::new(mensagem).size(12.0).color(cor));
    ui.add_space(6.0);
}

/// Linha discreta de metadados: rótulo à esquerda, valor à direita.
/// Sem card, sem sombra, sem caixa alta — usada em Sobre e Configurações.
pub fn linha(ui: &mut egui::Ui, rotulo: &str, valor: &str, p: &Palette) {
    ui.horizontal(|ui| {
        ui.label(egui::RichText::new(rotulo).size(12.0).color(p.ink_soft));
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.label(egui::RichText::new(valor).size(12.0).color(p.ink));
        });
    });
}

/// Aplica tema, cores e escala tipográfica. Chamado sempre que uma preferência muda.
///
/// `reduce_motion` (WCAG 2.3.3 / 2.2.2): zera `style.animation_time`.
pub fn apply(
    ctx: &egui::Context,
    tema: Tema,
    tamanho: TamanhoFonte,
    familia: FamiliaFonte,
    reduce_motion: bool,
) {
    let p = palette(tema);
    let mut visuals = match tema {
        Tema::Claro => Visuals::light(),
        Tema::Escuro | Tema::Sistema | Tema::Vidro => Visuals::dark(),
        // alto contraste parte da paleta clara e sobrescreve cores abaixo.
        Tema::AltoContraste => Visuals::light(),
    };

    visuals.panel_fill = p.paper;
    visuals.override_text_color = Some(p.ink);
    visuals.hyperlink_color = p.gold;
    visuals.faint_bg_color = p.gold_wash;
    visuals.extreme_bg_color = p.surface; // fundo de TextEdit, nunca branco/azul
    visuals.code.bg_color = p.gold_wash;
    visuals.selection.bg_fill = p.gold_wash;
    visuals.selection.stroke = Stroke::new(1.0_f32, p.gold);
    visuals.warn_fg_color = p.gold;
    visuals.error_fg_color = p.wine;
    visuals.grid.striped = false;
    visuals.table.striped = false;

    // Menus e popups (ComboBox) usam `window_fill`/`window_stroke` e
    // `menu_corner_radius`/`popup_shadow` do egui. Mantê-los na paleta evita
    // o popup branco no tema claro e o azul/noite no tema escuro.
    visuals.window_fill = p.surface;
    visuals.window_stroke = Stroke::new(1.0_f32, p.rule);
    let raio_janela: u8 = if p.vidro { 16 } else { 8 };
    visuals.window_corner_radius = egui::CornerRadius::same(raio_janela);
    visuals.menu_corner_radius = egui::CornerRadius::same(raio_janela);
    let sombra = egui::Shadow {
        offset: [0, 4],
        blur: 14,
        spread: 0,
        color: Color32::from_rgba_unmultiplied(0x1C, 0x19, 0x17, 28),
    };
    visuals.popup_shadow = sombra;
    visuals.window_shadow = sombra;

    let widget = &mut visuals.widgets;
    widget.noninteractive.bg_fill = p.paper;
    widget.noninteractive.weak_bg_fill = p.paper;
    widget.noninteractive.bg_stroke = Stroke::new(1.0_f32, p.rule);
    widget.noninteractive.fg_stroke = Stroke::new(1.0_f32, p.ink_soft);
    widget.noninteractive.corner_radius = if p.vidro {
        egui::CornerRadius::same(12)
    } else {
        egui::CornerRadius::ZERO
    };

    widget.inactive.bg_fill = p.surface;
    widget.inactive.weak_bg_fill = p.surface; // o botão do ComboBox usa `weak_bg_fill`
    widget.inactive.bg_stroke = Stroke::new(1.0_f32, p.rule);
    widget.inactive.fg_stroke = Stroke::new(1.0_f32, p.ink);
    widget.inactive.corner_radius = if p.vidro {
        egui::CornerRadius::same(12)
    } else {
        egui::CornerRadius::same(6)
    };

    widget.hovered.bg_fill = p.gold_wash;
    widget.hovered.weak_bg_fill = p.gold_wash;
    widget.hovered.bg_stroke = Stroke::new(1.0_f32, p.gold);
    widget.hovered.fg_stroke = Stroke::new(1.0_f32, p.ink);
    widget.hovered.corner_radius = if p.vidro {
        egui::CornerRadius::same(12)
    } else {
        egui::CornerRadius::same(6)
    };

    widget.active.bg_fill = p.gold_wash;
    widget.active.weak_bg_fill = p.gold_wash;
    widget.active.bg_stroke = Stroke::new(1.0_f32, p.gold);
    widget.active.fg_stroke = Stroke::new(1.0_f32, p.ink);
    widget.active.corner_radius = if p.vidro {
        egui::CornerRadius::same(12)
    } else {
        egui::CornerRadius::same(6)
    };

    // Estado do botão do ComboBox enquanto o menu está aberto: filete dourado
    // e fundo de superfície, coerente com o popup que ele abre.
    widget.open.bg_fill = p.surface;
    widget.open.weak_bg_fill = p.surface;
    widget.open.bg_stroke = Stroke::new(1.0_f32, p.gold);
    widget.open.fg_stroke = Stroke::new(1.0_f32, p.ink);
    widget.open.corner_radius = if p.vidro {
        egui::CornerRadius::same(12)
    } else {
        egui::CornerRadius::same(6)
    };

    let egui_theme = match tema {
        Tema::Claro | Tema::AltoContraste => egui::Theme::Light,
        Tema::Escuro | Tema::Sistema | Tema::Vidro => egui::Theme::Dark,
    };
    let mut style = (*ctx.style_of(egui_theme)).clone();
    style.visuals = visuals;
    style
        .text_styles
        .insert(TextStyle::Small, font_id(familia, 12.0));
    style
        .text_styles
        .insert(TextStyle::Body, font_id(familia, 14.0));
    style
        .text_styles
        .insert(TextStyle::Button, font_id(familia, 14.0));
    style
        .text_styles
        .insert(TextStyle::Heading, escritura_font(24.0));
    style.text_styles.insert(
        TextStyle::Name(ESCRITURA.into()),
        escritura_font(tamanho.px() + 2.0),
    );
    style
        .text_styles
        .insert(TextStyle::Name(UI_FONTE.into()), font_id(familia, 14.0));
    // reduce_motion: sem animações (WCAG 2.3.3).
    style.animation_time = if reduce_motion {
        0.0
    } else {
        style.animation_time
    };
    // Botões e selects mais folgados: padding horizontal generoso, altura
    // mínima de 30 px e espaçamento entre itens. Alvos críticos continuam
    // usando `ALVO_MINIMO` (WCAG ≥44 px) explicitamente.
    style.spacing.button_padding = egui::vec2(12.0, 6.0);
    style.spacing.item_spacing = egui::vec2(8.0, 8.0);
    style.spacing.interact_size.y = 30.0;
    style.spacing.combo_width = 160.0;
    style.spacing.menu_margin = egui::Margin::same(8);
    style.spacing.window_margin = egui::Margin::same(16);
    ctx.set_style_of(egui_theme, std::sync::Arc::new(style));
    ctx.set_theme(egui_theme);
    // #97: o zoom por teclado do egui conflita com `Ctrl+=/-/0` do texto;
    // a escala global continua no menu e nas Configurações.
    ctx.options_mut(|o| o.zoom_with_keyboard = false);
}

// ---------------------------------------------------------------------------
// Acessibilidade (#61 WCAG 2.2): contraste AA testado.

#[cfg(test)]
mod testes_contraste {
    use super::*;
    use crate::a11y::{compor_sobre, contrast_ratio, CONTRASTE_AA_NAO_TEXTO, CONTRASTE_AA_TEXTO};
    use crate::data::models::Tema;

    /// Cores de texto sobre fundos devem cumprir WCAG AA (≥4.5:1).
    ///
    /// #140: superfícies translúcidas (Vidro) são compostas sobre `paper`
    /// antes do cálculo — é a cor que o olho efetivamente vê.
    fn verifica_paleta(tema: Tema) {
        let p = palette(tema);
        let textos = [
            ("ink", p.ink),
            ("ink_soft", p.ink_soft),
            ("gold", p.gold),
            ("wine", p.wine),
            ("moss", p.moss),
        ];
        let fundos = [("paper", p.paper), ("surface", p.surface)];
        for (nome_t, cor_t) in textos {
            for (nome_f, cor_f) in fundos {
                let fundo_efetivo = compor_sobre(cor_f, p.paper);
                let texto_efetivo = compor_sobre(cor_t, fundo_efetivo);
                let razao = contrast_ratio(texto_efetivo, fundo_efetivo);
                assert!(
                    razao >= CONTRASTE_AA_TEXTO,
                    "WCAG AA falhou ({tema:?}): {nome_t} sobre {nome_f} = {razao:.2} < {CONTRASTE_AA_TEXTO}"
                );
            }
        }
    }

    #[test]
    fn contraste_wcag_aa_claro() {
        verifica_paleta(Tema::Claro);
    }

    #[test]
    fn contraste_wcag_aa_escuro() {
        verifica_paleta(Tema::Escuro);
    }

    #[test]
    fn contraste_wcag_aa_vidro() {
        // #140: o tema Vidro (superfícies translúcidas) também cumpre AA,
        // com o alfa composto sobre o `paper`.
        verifica_paleta(Tema::Vidro);
    }

    /// Elementos não-texto (`rule`, `gold`, `wine`, `moss`) sobre fundos ≥3:1.
    #[test]
    fn contraste_nao_texto_wcag_aa() {
        for tema in [Tema::Claro, Tema::Escuro, Tema::AltoContraste, Tema::Vidro] {
            let p = palette(tema);
            let elementos = [
                ("rule", p.rule),
                ("gold", p.gold),
                ("wine", p.wine),
                ("moss", p.moss),
            ];
            let fundos = [("paper", p.paper), ("surface", p.surface)];
            for (nome_e, cor_e) in elementos {
                for (nome_f, cor_f) in fundos {
                    let fundo_efetivo = compor_sobre(cor_f, p.paper);
                    let elemento_efetivo = compor_sobre(cor_e, fundo_efetivo);
                    let razao = contrast_ratio(elemento_efetivo, fundo_efetivo);
                    assert!(razao >= CONTRASTE_AA_NAO_TEXTO,
                        "WCAG 1.4.11 falhou ({tema:?}): {nome_e} sobre {nome_f} = {razao:.2} < {CONTRASTE_AA_NAO_TEXTO}");
                }
            }
        }
    }

    /// Botão primário: texto `sobre_ouro` sobre os três estados do ouro.
    #[test]
    fn contraste_texto_botao_primario() {
        for tema in [Tema::Claro, Tema::Escuro, Tema::AltoContraste, Tema::Vidro] {
            let p = palette(tema);
            for (nome, fundo) in [
                ("gold", p.gold),
                ("gold_forte", p.gold_forte),
                ("gold_pressionado", p.gold_pressionado),
            ] {
                let razao = contrast_ratio(p.sobre_ouro, fundo);
                assert!(
                    razao >= CONTRASTE_AA_TEXTO,
                    "botão primário ({tema:?}): sobre_ouro sobre {nome} = {razao:.2} < {CONTRASTE_AA_TEXTO}"
                );
            }
        }
    }

    #[test]
    fn contraste_wcag_aa_alto_contraste() {
        let p = palette(Tema::AltoContraste);
        verifica_paleta(Tema::AltoContraste);
        // Alto contraste: texto puro sobre fundo puro.
        assert!(contrast_ratio(p.ink, p.paper) >= crate::a11y::CONTRASTE_AAA_TEXTO);
    }

    #[test]
    fn alvo_minimo_wcag_2_5_5() {
        // WCAG 2.2 — 2.5.5 Target Size (AAA): ≥44×44 px; issue #61 exige ≥44.
        const { assert!(ALVO_MINIMO >= 44.0) };
    }
}
