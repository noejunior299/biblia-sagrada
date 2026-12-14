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

/// Renderiza o card em memória (testável sem tocar no disco).
pub fn render_card(versiculo: &str, referencia: &str) -> Result<RgbaImage> {
    let fonte_escritura = FontRef::try_from_slice(LITERATA)
        .map_err(|e| BibliaError::Outro(format!("fonte de escrita inválida: {e}")))?;
    let fonte_ui = FontRef::try_from_slice(SOURCE_SANS)
        .map_err(|e| BibliaError::Outro(format!("fonte de interface inválida: {e}")))?;

    let mut img = RgbaImage::from_pixel(LARGURA, ALTURA, Rgba([PAPEL[0], PAPEL[1], PAPEL[2], 255]));

    // Cabeçalho.
    desenhar_texto(
        &mut img,
        &fonte_ui,
        "VERSÍCULO DO DIA",
        MARGEM,
        120.0,
        26.0,
        OURO,
    );

    // Corpo: Literata, quebrado na largura útil (com recuo do filete).
    let recuo = 44.0;
    let largura_texto = LARGURA as f32 - 2.0 * MARGEM - recuo;
    // #118: versículos longos (o maior da KJA tem 525 caracteres) não cabem
    // a 54px — a escala desce até o bloco + referência ficarem no card.
    let (escala_corpo, linhas) = layout_corpo(&fonte_escritura, versiculo, largura_texto);
    let altura_linha = escala_corpo * 1.42;
    let bloco = linhas.len() as f32 * altura_linha;
    // Centraliza verticalmente o bloco entre o cabeçalho e a referência.
    let mut y = ((ALTURA as f32 - bloco) / 2.0).max(220.0) + escala_corpo;
    for linha in &linhas {
        desenhar_texto(
            &mut img,
            &fonte_escritura,
            linha,
            MARGEM + recuo,
            y,
            escala_corpo,
            TINTA,
        );
        y += altura_linha;
    }

    // Filete dourado à esquerda do bloco.
    let topo = (ALTURA as f32 - bloco) / 2.0 - 20.0;
    let base = topo + bloco + 24.0;
    for py in topo.max(0.0) as u32..base.min(ALTURA as f32) as u32 {
        for px in (MARGEM as u32)..(MARGEM as u32 + 3) {
            img.put_pixel(px, py, Rgba([OURO[0], OURO[1], OURO[2], 255]));
        }
    }

    // Referência.
    desenhar_texto(
        &mut img,
        &fonte_ui,
        referencia,
        MARGEM + recuo,
        y + 26.0,
        34.0,
        OURO,
    );

    // Rodapé.
    for px in (MARGEM as u32)..(LARGURA - MARGEM as u32) {
        img.put_pixel(px, ALTURA - 150, Rgba([OURO[0], OURO[1], OURO[2], 90]));
    }
    desenhar_texto(
        &mut img,
        &fonte_ui,
        "Bíblia Sagrada · King James em Português",
        MARGEM,
        ALTURA as f32 - 90.0,
        24.0,
        SUAVE,
    );

    Ok(img)
}

/// Escolhe a escala do corpo (começando em 54px) e quebra `texto` de modo
/// que o bloco + referência fiquem entre o cabeçalho e o rodapé (#118).
/// Só reduz a fonte quando o texto longo exige; textos curtos ficam a 54px.
fn layout_corpo(fonte: &FontRef<'_>, texto: &str, largura_texto: f32) -> (f32, Vec<String>) {
    let mut escala = 54.0_f32;
    loop {
        let linhas = quebrar_linhas(fonte, escala, texto, largura_texto);
        let bloco = linhas.len() as f32 * escala * 1.42;
        let topo = ((ALTURA as f32 - bloco) / 2.0).max(220.0) + escala;
        let referencia_base = topo + bloco + 26.0;
        if referencia_base < ALTURA as f32 - 170.0 || escala <= 20.0 {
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
                if px < 0 || py < 0 || px as u32 >= LARGURA || py as u32 >= ALTURA {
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
        let (escala, linhas) = layout_corpo(&fonte, longo, largura);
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
    fn card_grava_arquivo() {
        let caminho = std::env::temp_dir().join("biblia-sagrada-card-teste.png");
        let (w, h) = gerar_card("Texto de teste.", "Salmo 117:1", &caminho).unwrap();
        assert_eq!((w, h), (LARGURA, ALTURA));
        let bytes = std::fs::read(&caminho).unwrap();
        assert_eq!(&bytes[..8], b"\x89PNG\r\n\x1a\n");
        let _ = std::fs::remove_file(&caminho);
    }
}
