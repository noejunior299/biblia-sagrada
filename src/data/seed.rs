//! Seed canônico a partir de `assets/KJA.json` (emitido no binário).
//!
//! O JSON é um array de 66 objetos: `{ "abbrev": ..., "chapters": [[versos]], "name": ... }`.
//! A ordem do array é a ordem canônica dos livros: 66 livros, 1.189 capítulos,
//! 31.102 versículos. Abreviações e nomes são os do próprio JSON (`Êx`, `1Tn`,
//! `Cânticos`, `Lamentações de Jeremias`), não os do legado TypeScript.

use serde::Deserialize;

use crate::data::models::{BibliaError, Livro, Result, Testamento};

/// 39 livros do Antigo Testamento, pelas abreviações reais do KJA.json.
const ABREVIACOES_AT: &[&str] = &[
    "Gn", "Êx", "Lv", "Nm", "Dt", "Js", "Jz", "Rt", "1Sm", "2Sm", "1Rs", "2Rs", "1Cr", "2Cr", "Ed",
    "Ne", "Et", "Jó", "Sl", "Pv", "Ec", "Ct", "Is", "Jr", "Lm", "Ez", "Dn", "Os", "Jl", "Am", "Ob",
    "Jn", "Mq", "Na", "Hc", "Sf", "Ag", "Zc", "Ml",
];

/// 27 livros do Novo Testamento, pelas abreviações reais do KJA.json.
const ABREVIACOES_NT: &[&str] = &[
    "Mt", "Mc", "Lc", "Jo", "At", "Rm", "1Co", "2Co", "Gl", "Ef", "Fp", "Cl", "1Ts", "2Ts", "1Tn",
    "2Tm", "Tt", "Fm", "Hb", "Tg", "1Pe", "2Pe", "1Jo", "2Jo", "3Jo", "Jd", "Ap",
];

#[derive(Debug, Deserialize)]
struct LivroJson {
    abbrev: String,
    chapters: Vec<Vec<String>>,
    name: String,
}

/// Capítulo pronto para inserção no banco.
#[derive(Debug, Clone)]
pub struct CapituloSeed {
    pub livro_id: i64,
    pub numero: i32,
    pub versiculos_total: i32,
}

/// Versículo pronto para inserção no banco, com id sequencial determinístico.
#[derive(Debug, Clone)]
pub struct VersiculoSeed {
    pub id: i64,
    pub livro_id: i64,
    pub capitulo: i32,
    pub numero: i32,
    pub texto: String,
}

fn livros_json() -> Result<Vec<LivroJson>> {
    // Caminho relativo a src/data/seed.rs: ../../assets/KJA.json
    Ok(serde_json::from_str(include_str!("../../assets/KJA.json"))?)
}

fn testamento(indice: usize, abreviacao: &str) -> Testamento {
    if ABREVIACOES_AT.contains(&abreviacao) {
        Testamento::Antigo
    } else if ABREVIACOES_NT.contains(&abreviacao) {
        Testamento::Novo
    } else if indice < ABREVIACOES_AT.len() {
        // Fallback defensivo se o JSON ganhar/perder uma abreviação.
        Testamento::Antigo
    } else {
        Testamento::Novo
    }
}

/// Faz o parse uma única vez e devolve livros, capítulos e versículos.
pub fn carregar_tudo() -> Result<(Vec<Livro>, Vec<CapituloSeed>, Vec<VersiculoSeed>)> {
    let mut json = livros_json()?;
    let mut livros = Vec::with_capacity(json.len());
    let mut capitulos = Vec::with_capacity(1_189);
    let mut versiculos = Vec::with_capacity(31_102);
    let mut proximo_versiculo_id: i64 = 1;

    for (indice, livro) in json.iter_mut().enumerate() {
        let id = (indice + 1) as i64;
        let ordem = (indice + 1) as i32;

        for (cap_idx, versos) in livro.chapters.iter_mut().enumerate() {
            capitulos.push(CapituloSeed {
                livro_id: id,
                numero: (cap_idx + 1) as i32,
                versiculos_total: versos.len() as i32,
            });

            // Move o texto do JSON parseado em vez de clonar 31.102 Strings.
            for (ver_idx, texto) in versos.drain(..).enumerate() {
                versiculos.push(VersiculoSeed {
                    id: proximo_versiculo_id,
                    livro_id: id,
                    capitulo: (cap_idx + 1) as i32,
                    numero: (ver_idx + 1) as i32,
                    texto,
                });
                proximo_versiculo_id += 1;
            }
        }

        livros.push(Livro {
            id,
            nome: livro.name.clone(),
            abreviacao: livro.abbrev.clone(),
            testamento: testamento(indice, &livro.abbrev),
            ordem,
            capitulos_total: livro.chapters.len() as i32,
        });
    }

    if livros.len() != 66 {
        return Err(BibliaError::Outro(format!(
            "KJA.json deveria conter 66 livros, encontrou {}",
            livros.len()
        )));
    }

    Ok((livros, capitulos, versiculos))
}

/// Os 66 livros em ordem canônica, com ids e `ordem` sequenciais a partir de 1.
pub fn carregar_livros() -> Result<Vec<Livro>> {
    let (livros, _, _) = carregar_tudo()?;
    Ok(livros)
}

/// Os 31.102 versículos, com ids sequenciais a partir de 1 (Gn 1:1 = id 1).
pub fn versiculos_do_json() -> Result<Vec<VersiculoSeed>> {
    let (_, _, versiculos) = carregar_tudo()?;
    Ok(versiculos)
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn listas_de_testamento() {
        assert_eq!(ABREVIACOES_AT.len(), 39);
        assert_eq!(ABREVIACOES_NT.len(), 27);
        assert!(ABREVIACOES_AT.contains(&"Êx"));
        assert!(ABREVIACOES_AT.contains(&"Lm"));
        assert!(ABREVIACOES_NT.contains(&"1Tn"));
        assert!(ABREVIACOES_NT.contains(&"Ap"));
    }

    #[test]
    fn contagens_do_seed() {
        let (livros, capitulos, versiculos) = carregar_tudo().unwrap();
        assert_eq!(livros.len(), 66);
        assert_eq!(capitulos.len(), 1_189);
        assert_eq!(versiculos.len(), 31_102);
        assert_eq!(
            versiculos[0].texto,
            "No princípio, Deus criou os céus e a terra."
        );
        let cant = livros.iter().find(|l| l.abreviacao == "Ct").unwrap();
        assert_eq!(cant.nome, "Cânticos");
        assert_eq!(cant.testamento, Testamento::Antigo);
        let lm = livros.iter().find(|l| l.abreviacao == "Lm").unwrap();
        assert_eq!(lm.nome, "Lamentações de Jeremias");
        let tn = livros.iter().find(|l| l.abreviacao == "1Tn").unwrap();
        assert_eq!(tn.testamento, Testamento::Novo);
    }
}
