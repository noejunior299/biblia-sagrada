//! Geração de texto `.ics` (RFC 5545) para planos de leitura (#150: ex‑service.rs).

/// Dobra uma linha lógica do `.ics` em linhas físicas de até 75 octetos
/// (RFC 5545 §3.1): a primeira leva até 75 octetos; as continuações levam
/// um espaço inicial e até 74 octetos, sempre em fronteira de caractere.
pub fn dobrar_linha_ics(linha: &str) -> String {
    if linha.len() <= 75 {
        return linha.to_string();
    }
    let mut saida = String::new();
    let mut resto = linha;
    let mut primeiro = true;
    while !resto.is_empty() {
        let limite = if primeiro { 75 } else { 74 };
        if resto.len() <= limite {
            if !primeiro {
                saida.push(' ');
            }
            saida.push_str(resto);
            break;
        }
        let mut corte = limite;
        while !resto.is_char_boundary(corte) {
            corte -= 1;
        }
        if !primeiro {
            saida.push(' ');
        }
        saida.push_str(&resto[..corte]);
        saida.push_str("\r\n");
        resto = &resto[corte..];
        primeiro = false;
    }
    saida
}

pub fn escapar_ics(texto: &str) -> String {
    texto
        .replace('\\', "\\\\")
        .replace(';', "\\;")
        .replace(',', "\\,")
        .replace('\n', "\\n")
}
