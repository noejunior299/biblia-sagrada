//! Helpers de apresentação: referências, datas relativas, truncamento e
//! destaque de termos em texto (sem HTML — soma de seções `RichText`/`LayoutJob`).

use chrono::{NaiveDate, NaiveDateTime, Utc};
use eframe::egui;

/// Referência no formato pt-BR: `Mt 15,3`.
pub fn referencia(abreviacao: &str, capitulo: i32, versiculo: i32) -> String {
    format!("{} {},{}", abreviacao, capitulo, versiculo)
}

/// Datas do SQLite chegam como `YYYY-MM-DD HH:MM:SS` (TEXT ISO).
/// Aceita também `YYYY-MM-DDTHH:MM:SS` e `YYYY-MM-DD` por robustez.
pub fn data_relativa(iso: &str) -> String {
    let valor = iso.trim();
    let data = NaiveDateTime::parse_from_str(valor, "%Y-%m-%d %H:%M:%S")
        .or_else(|_| NaiveDateTime::parse_from_str(valor, "%Y-%m-%dT%H:%M:%S"))
        .or_else(|_| {
            NaiveDate::parse_from_str(valor, "%Y-%m-%d").and_then(|_| {
                NaiveDateTime::parse_from_str(&format!("{} 00:00:00", valor), "%Y-%m-%d %H:%M:%S")
            })
        });
    let data = match data {
        Ok(d) => d,
        Err(_) => return valor.to_string(),
    };

    // `CURRENT_TIMESTAMP` do SQLite é UTC; comparar com a hora local daria
    // defasagem de fuso horário em instalações fora de UTC.
    let minutos = (Utc::now().naive_utc() - data).num_minutes();
    if minutos < 1 {
        "agora mesmo".to_string()
    } else if minutos < 60 {
        format!("há {} min", minutos)
    } else if minutos < 60 * 24 {
        format!("há {} h", minutos / 60)
    } else if minutos < 60 * 24 * 7 {
        let dias = minutos / (60 * 24);
        format!("há {} {}", dias, if dias == 1 { "dia" } else { "dias" })
    } else {
        data.format("%d/%m/%Y").to_string()
    }
}

/// Trunca por caracteres (não por bytes), acrescentando reticências.
pub fn truncar(s: &str, max: usize) -> String {
    if max == 0 {
        return String::new();
    }
    let mut out: String = s.chars().take(max).collect();
    if s.chars().count() > max {
        out.push('…');
    }
    out
}

/// Normalização simples para busca/acento: minúsculas sem diacríticos.
/// Cada caractere de entrada gera exatamente um caractere de saída, o que
/// permite mapear os índices do termo de volta para os bytes do texto original.
fn sem_acento(c: char) -> char {
    match c {
        'á' | 'à' | 'â' | 'ã' | 'ä' | 'å' | 'Á' | 'À' | 'Â' | 'Ã' | 'Ä' | 'Å' => 'a',
        'é' | 'è' | 'ê' | 'ë' | 'É' | 'È' | 'Ê' | 'Ë' => 'e',
        'í' | 'ì' | 'î' | 'ï' | 'Í' | 'Ì' | 'Î' | 'Ï' => 'i',
        'ó' | 'ò' | 'ô' | 'õ' | 'ö' | 'Ó' | 'Ò' | 'Ô' | 'Õ' | 'Ö' => 'o',
        'ú' | 'ù' | 'û' | 'ü' | 'Ú' | 'Ù' | 'Û' | 'Ü' => 'u',
        'ç' | 'Ç' => 'c',
        'ñ' | 'Ñ' => 'n',
        _ => c.to_ascii_lowercase(),
    }
}

pub fn normalizar(s: &str) -> String {
    s.chars().map(sem_acento).collect()
}

/// Desenha o texto com o termo buscado sublinhado e na cor `cor`.
/// Sem HTML: cada trecho é uma seção `egui::text::LayoutJob` (equivalente a
/// encadear `RichText::underline().color(...)`), renderizada por um único label.
pub fn destacar(
    ui: &mut egui::Ui,
    texto: &str,
    termo: &str,
    corpo: egui::TextStyle,
    cor: egui::Color32,
) {
    let fonte = ui
        .style()
        .text_styles
        .get(&corpo)
        .cloned()
        .unwrap_or_else(|| egui::FontId::proportional(16.0));

    let agulha = normalizar(termo);
    if agulha.trim().is_empty() {
        ui.label(egui::RichText::new(texto).font(fonte));
        return;
    }

    // `posicoes[byte_normalizado]` = byte correspondente no texto original.
    let mut normalizado = String::with_capacity(texto.len());
    let mut posicoes: Vec<usize> = Vec::with_capacity(texto.len());
    for (byte, ch) in texto.char_indices() {
        let inicio = normalizado.len();
        normalizado.push(sem_acento(ch));
        for _ in inicio..normalizado.len() {
            posicoes.push(byte);
        }
    }

    let formato_normal = egui::TextFormat {
        font_id: fonte.clone(),
        color: ui.visuals().text_color(),
        ..Default::default()
    };
    let formato_destaque = egui::TextFormat {
        font_id: fonte,
        color: cor,
        underline: egui::Stroke::new(1.0_f32, cor),
        ..Default::default()
    };

    let mut job = egui::text::LayoutJob::default();
    let mut cursor = 0usize;
    for (ini, _) in normalizado.match_indices(&agulha) {
        let inicio = posicoes[ini];
        let fim = posicoes
            .get(ini + agulha.len())
            .copied()
            .unwrap_or(texto.len());
        if inicio < cursor || fim > texto.len() {
            continue;
        }
        if inicio > cursor {
            job.append(&texto[cursor..inicio], 0.0, formato_normal.clone());
        }
        job.append(&texto[inicio..fim], 0.0, formato_destaque.clone());
        cursor = fim;
    }
    if cursor < texto.len() {
        job.append(&texto[cursor..], 0.0, formato_normal);
    }
    ui.label(job);
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn referencia_br() {
        assert_eq!(referencia("Mt", 15, 3), "Mt 15,3");
    }

    #[test]
    fn truncamento() {
        assert_eq!(truncar("abcdef", 3), "abc…");
        assert_eq!(truncar("abc", 10), "abc");
        assert_eq!(truncar("ação", 2), "aç…"); // conta caracteres, não bytes
    }

    #[test]
    fn normalizacao() {
        assert_eq!(normalizar("Canção de Deus"), "cancao de deus");
    }

    #[test]
    fn datas() {
        assert_eq!(data_relativa("data-invalida"), "data-invalida");
        let agora = Utc::now()
            .naive_utc()
            .format("%Y-%m-%d %H:%M:%S")
            .to_string();
        assert_eq!(data_relativa(&agora), "agora mesmo");
        let antiga = "2020-01-02 03:04:05";
        assert_eq!(data_relativa(antiga), "02/01/2020");
    }
}
