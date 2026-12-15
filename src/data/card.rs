//! Card PNG do versículo do dia (#106).
//!
//! Renderização local, sem dependência externa em runtime: `ab_glyph` rasteriza
//! as fontes embutidas (mesmas do app) e `image` grava o PNG. O card é
//! 1080×1080, na paleta papel/tinta/ouro.

use std::path::Path;

use ab_glyph::{Font, FontRef, PxScale, ScaleFont};
use image::{Rgba, RgbaImage};

use crate::data::models::{BibliaError, Result};

const LARGURA: u32 = 1080;
const ALTURA: u32 = 1080;
const MARGEM: f32 = 96.0;

const PAPEL: [u8; 3] = [0xF5, 0xF2, 0xEA];
const TINTA: [u8; 3] = [0x1C, 0x19, 0x17];
const OURO: [u8; 3] = [0x7A, 0x5A, 0x28];
const SUAVE: [u8; 3] = [0x6B, 0x62, 0x56];

/// Formato do card compartilhável (#156).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum FormatoCard {
    #[default]
    Quadrado,
    Story,
    Paisagem,
}

impl FormatoCard {
    /// Dimensões `(largura, altura)` do formato.
    pub fn dimensoes(self) -> (u32, u32) {
        match self {
            Self::Quadrado => (1080, 1080),
            Self::Story => (1080, 1920),
            Self::Paisagem => (1920, 1080),
        }
    }

    /// Rótulo para seletores de UI.
    pub fn rotulo(self) -> &'static str {
        match self {
            Self::Quadrado => "Quadrado (1080×1080)",
            Self::Story => "Story (1080×1920)",
            Self::Paisagem => "Paisagem (1920×1080)",
        }
    }

    /// Sufixo de arquivo.
    pub fn slug(self) -> &'static str {
        match self {
            Self::Quadrado => "quadrado",
            Self::Story => "story",
            Self::Paisagem => "paisagem",
        }
    }
}

const LITERATA: &[u8] = include_bytes!("../../assets/fonts/Literata-Variable.ttf");
const SOURCE_SANS: &[u8] = include_bytes!("../../assets/fonts/SourceSans3-Variable.ttf");

/// Gera o card em `caminho` (PNG) e devolve as dimensões.
pub fn gerar_card(versiculo: &str, referencia: &str, caminho: &Path) -> Result<(u32, u32)> {
    let imagem = render_card(versiculo, referencia)?;
    imagem
        .save(caminho)
        .map_err(|e| BibliaError::Outro(format!("salvar card PNG: {e}")))?;
    Ok((LARGURA, ALTURA))
}

/// Gera o card em `largura`×`altura` em `caminho` (#156) e devolve as dimensões.
pub fn gerar_card_tamanho(
    versiculo: &str,
    referencia: &str,
    caminho: &Path,
    largura: u32,
    altura: u32,
) -> Result<(u32, u32)> {
    let imagem = render_card_tamanho(versiculo, referencia, largura, altura)?;
    imagem
        .save(caminho)
        .map_err(|e| BibliaError::Outro(format!("salvar card PNG: {e}")))?;
    Ok((largura, altura))
}

/// Renderiza o card quadrado 1080×1080 em memória (testável sem tocar no disco).
pub fn render_card(versiculo: &str, referencia: &str) -> Result<RgbaImage> {
    render_card_tamanho(versiculo, referencia, LARGURA, ALTURA)
}

/// Renderiza o card em `largura`×`altura` (#156: story/paisagem além do quadrado).
///
/// Todas as medidas derivam proporcionalmente do formato 1080×1080: margens
/// e fontes pela largura; cabeçalho, topo mínimo e rodapé pela altura.
pub fn render_card_tamanho(
    versiculo: &str,
    referencia: &str,
    largura: u32,
    altura: u32,
) -> Result<RgbaImage> {
    let fonte_escritura = FontRef::try_from_slice(LITERATA)
        .map_err(|e| BibliaError::Outro(format!("fonte de escrita inválida: {e}")))?;
    let fonte_ui = FontRef::try_from_slice(SOURCE_SANS)
        .map_err(|e| BibliaError::Outro(format!("fonte de interface inválida: {e}")))?;

    let largura_f = largura as f32;
    let altura_f = altura as f32;
    let margem = (largura_f * (MARGEM / LARGURA as f32)).max(48.0);
    let escala_ui = (26.0 * largura_f / 1080.0).clamp(18.0, 40.0);

    let mut img = RgbaImage::from_pixel(largura, altura, Rgba([PAPEL[0], PAPEL[1], PAPEL[2], 255]));

    // Cabeçalho.
    desenhar_texto(
        &mut img,
        &fonte_ui,
        "VERSÍCULO DO DIA",
        margem,
        altura_f * (120.0 / 1080.0),
        escala_ui,
        OURO,
    );

    // Corpo: Literata, quebrado na largura útil (com recuo do filete).
    let recuo = (44.0 * largura_f / 1080.0).clamp(20.0, 96.0);
    let largura_texto = largura_f - 2.0 * margem - recuo;
    // #118: versículos longos (o maior da KJA tem 525 caracteres) não cabem
    // na escala inicial — ela desce até o bloco + referência ficarem no card.
    let escala_inicial = (54.0 * largura_f / 1080.0).clamp(24.0, 72.0);
    let (escala_corpo, linhas) = layout_corpo(
        &fonte_escritura,
        versiculo,
        largura_texto,
        altura_f,
        escala_inicial,
    );
    let altura_linha = escala_corpo * 1.42;
    let bloco = linhas.len() as f32 * altura_linha;
    // Centraliza verticalmente o bloco entre o cabeçalho e a referência.
    let mut y = ((altura_f - bloco) / 2.0).max(altura_f * (220.0 / 1080.0)) + escala_corpo;
    for linha in &linhas {
        desenhar_texto(
            &mut img,
            &fonte_escritura,
            linha,
            margem + recuo,
            y,
            escala_corpo,
            TINTA,
        );
        y += altura_linha;
    }

    // Filete dourado à esquerda do bloco.
    let topo = (altura_f - bloco) / 2.0 - 20.0;
    let base = topo + bloco + 24.0;
    for py in topo.max(0.0) as u32..base.min(altura_f) as u32 {
        for px in (margem as u32)..(margem as u32 + 3) {
            img.put_pixel(px, py, Rgba([OURO[0], OURO[1], OURO[2], 255]));
        }
    }

    // Referência.
    desenhar_texto(
        &mut img,
        &fonte_ui,
        referencia,
        margem + recuo,
        y + 26.0 * (altura_f / 1080.0),
        (34.0 * largura_f / 1080.0).clamp(24.0, 52.0),
        OURO,
    );

    // Rodapé.
    let rodape_y = (altura_f * (1.0 - 150.0 / 1080.0)) as u32;
    for px in (margem as u32)..(largura - margem as u32) {
        img.put_pixel(px, rodape_y, Rgba([OURO[0], OURO[1], OURO[2], 90]));
    }
    desenhar_texto(
        &mut img,
        &fonte_ui,
        "Bíblia Sagrada · King James em Português",
        margem,
        altura_f * (1.0 - 90.0 / 1080.0),
        (24.0 * largura_f / 1080.0).clamp(18.0, 36.0),
        SUAVE,
    );

    Ok(img)
}

/// Escolhe a escala do corpo (começando em `escala_inicial`) e quebra `texto`
/// de modo que bloco + referência fiquem entre o cabeçalho e o rodapé
/// (#118/#156). Só reduz a fonte quando o texto longo exige.
fn layout_corpo(
    fonte: &FontRef<'_>,
    texto: &str,
    largura_texto: f32,
    altura: f32,
    escala_inicial: f32,
) -> (f32, Vec<String>) {
    let topo_minimo = altura * (220.0 / 1080.0);
    let limite_rodape = altura * (1.0 - 170.0 / 1080.0);
    let mut escala = escala_inicial;
    loop {
        let linhas = quebrar_linhas(fonte, escala, texto, largura_texto);
        let bloco = linhas.len() as f32 * escala * 1.42;
        let topo = ((altura - bloco) / 2.0).max(topo_minimo) + escala;
        let referencia_base = topo + bloco + 26.0 * (altura / 1080.0);
        if referencia_base < limite_rodape || escala <= 20.0 {
            return (escala, linhas);
        }
        escala -= 2.0;
    }
}

/// Quebra `texto` em linhas que caibam em `largura_max`.
fn quebrar_linhas(fonte: &FontRef<'_>, tamanho: f32, texto: &str, largura_max: f32) -> Vec<String> {
    let escala = PxScale::from(tamanho);
    let medidas = fonte.as_scaled(escala);
    let largura = |s: &str| -> f32 {
        s.chars()
            .map(|c| medidas.h_advance(fonte.glyph_id(c)))
            .sum()
    };
    let mut linhas = Vec::new();
    let mut atual = String::new();
    for palavra in texto.split_whitespace() {
        let teste = if atual.is_empty() {
            palavra.to_owned()
        } else {
            format!("{atual} {palavra}")
        };
        if !atual.is_empty() && largura(&teste) > largura_max {
            linhas.push(std::mem::take(&mut atual));
            atual = palavra.to_owned();
        } else {
            atual = teste;
        }
    }
    if !atual.is_empty() {
        linhas.push(atual);
    }
    linhas
}

/// Desenha uma linha de texto com antialiasing (cobertura do outline).
fn desenhar_texto(
    img: &mut RgbaImage,
    fonte: &FontRef<'_>,
    texto: &str,
    x0: f32,
    y_base: f32,
    tamanho: f32,
    cor: [u8; 3],
) {
    let escala = PxScale::from(tamanho);
    let medidas = fonte.as_scaled(escala);
    let mut x = x0;
    for c in texto.chars() {
        let id = fonte.glyph_id(c);
        let glifo = id.with_scale_and_position(escala, ab_glyph::point(x, y_base));
        if let Some(outline) = fonte.outline_glyph(glifo) {
            let limites = outline.px_bounds();
            outline.draw(|gx, gy, cobertura| {
                let px = limites.min.x as i32 + gx as i32;
                let py = limites.min.y as i32 + gy as i32;
                if px < 0 || py < 0 || px as u32 >= img.width() || py as u32 >= img.height() {
                    return;
                }
                let px = px as u32;
                let py = py as u32;
                let fundo = img.get_pixel(px, py);
                let misturar = |frente: u8, atras: u8| -> u8 {
                    (frente as f32 * cobertura + atras as f32 * (1.0 - cobertura)).round() as u8
                };
                img.put_pixel(
                    px,
                    py,
                    Rgba([
                        misturar(cor[0], fundo[0]),
                        misturar(cor[1], fundo[1]),
                        misturar(cor[2], fundo[2]),
                        255,
                    ]),
                );
            });
        }
        x += medidas.h_advance(id);
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn card_renderiza_png_1080() {
        let img = render_card("No princípio criou Deus os céus e a terra.", "Gênesis 1:1")
            .expect("renderizar card");
        assert_eq!(img.dimensions(), (LARGURA, ALTURA));
        // Papel no canto; algo diferente dele no meio (texto/filete).
        assert_eq!(img.get_pixel(0, 0).0, [PAPEL[0], PAPEL[1], PAPEL[2], 255]);
        let pintados = img.pixels().filter(|p| p.0[..3] != PAPEL[..]).count();
        assert!(pintados > 1000, "card deve conter texto desenhado");
    }

    #[test]
    fn card_versiculo_longo_cabe() {
        let fonte = FontRef::try_from_slice(LITERATA).expect("fonte de escrita");
        // Versículo longo, perto do máximo da KJA (525 caracteres).
        let longo = "Seja, portanto, qual for o processo que apresentarem diante de vós vossos irmãos residentes nas cidades, e sobre eles cair o julgamento, examinai com diligência a causa e, havendo verdade, não vos desvieis do caminho da justiça e da misericórdia para com os pobres e necessitados, porque o Senhor vosso Deus vos julgará pelo que fizerdes ao menor dos seus irmãos.";
        assert!(longo.len() > 300);
        let largura = LARGURA as f32 - 2.0 * MARGEM - 44.0;
        let (escala, linhas) = layout_corpo(&fonte, longo, largura, ALTURA as f32, 54.0);
        assert!(escala < 54.0, "texto longo deve reduzir a fonte: {escala}");
        let bloco = linhas.len() as f32 * escala * 1.42;
        let topo = ((ALTURA as f32 - bloco) / 2.0).max(220.0) + escala;
        let referencia_base = topo + bloco + 26.0;
        assert!(
            referencia_base < ALTURA as f32 - 170.0,
            "referência na base {referencia_base} deve ficar acima do rodapé"
        );
        // E o card inteiro renderiza dentro das dimensões.
        let img = render_card(longo, "Referência longa 1:1").expect("renderizar card longo");
        assert_eq!(img.dimensions(), (LARGURA, ALTURA));
        let pintados = img.pixels().filter(|p| p.0[..3] != PAPEL[..]).count();
        assert!(pintados > 1000, "card longo deve conter texto desenhado");
    }

    #[test]
    fn card_formatos_story_e_paisagem() {
        // #156: os três formatos renderizam nas dimensões pedidas...
        for (largura, altura) in [(1080_u32, 1080_u32), (1080, 1920), (1920, 1080)] {
            let img = render_card_tamanho(
                "No princípio criou Deus os céus e a terra.",
                "Gênesis 1:1",
                largura,
                altura,
            )
            .expect("renderizar card no formato");
            assert_eq!(img.dimensions(), (largura, altura));
            let pintados = img.pixels().filter(|p| p.0[..3] != PAPEL[..]).count();
            assert!(pintados > 1000, "formato {largura}x{altura} sem texto");
        }
        // ...e versículo longo cabe também no story (layout proporcional).
        let fonte = FontRef::try_from_slice(LITERATA).expect("fonte de escrita");
        let longo = "palavra ".repeat(80);
        let (escala, linhas) = layout_corpo(&fonte, &longo, 1080.0 - 192.0 - 44.0, 1920.0, 54.0);
        let bloco = linhas.len() as f32 * escala * 1.42;
        let topo = ((1920.0 - bloco) / 2.0).max(1920.0 * (220.0 / 1080.0)) + escala;
        let referencia_base = topo + bloco + 26.0 * (1920.0 / 1080.0);
        assert!(
            referencia_base < 1920.0 * (1.0 - 170.0 / 1080.0),
            "story: referência na base {referencia_base} deve ficar acima do rodapé"
        );
    }

    #[test]
    fn card_grava_arquivo() {
        let caminho = std::env::temp_dir().join("biblia-sagrada-card-teste.png");
        let (w, h) = gerar_card("Texto de teste.", "Salmo 117:1", &caminho).unwrap();
        assert_eq!((w, h), (LARGURA, ALTURA));
        let bytes = std::fs::read(&caminho).unwrap();
        assert_eq!(&bytes[..8], b"\x89PNG\r\n\x1a\n");
        let _ = std::fs::remove_file(&caminho);
    }
}
