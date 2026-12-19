//! Submódulo de `data::service` (traducao), dividido do monolito.
//!
//! Acessa campos e helpers privados do módulo pai (`super`), garantido
//! pela hierarquia de módulos do Rust; nada de estado novo aqui.

use super::*;

impl SqliteBibliaService {
    /// Id da tradução importada nomeada em `versao_biblia`, se houver (#191).
    pub(super) fn traducao_selecionada_id(&self) -> Result<Option<i64>> {
        let nome: Option<String> = self
            .conn
            .query_row(
                "SELECT valor FROM configuracoes WHERE chave = ?1",
                params![crate::data::models::chaves_config::VERSAO_BIBLIA],
                |r| r.get(0),
            )
            .optional()?;
        match nome {
            Some(nome) if nome != VERSAO_BIBLIA_PADRAO => {
                let id: Option<i64> = self
                    .conn
                    .query_row(
                        "SELECT id FROM traducoes WHERE nome = ?1",
                        params![nome],
                        |r| r.get(0),
                    )
                    .optional()?;
                Ok(id)
            }
            _ => Ok(None),
        }
    }

    /// Pacotes de tradução importados (#191), em ordem alfabética.
    pub fn traducoes_importadas(&self) -> Result<Vec<TraducaoImportada>> {
        let mut stmt = self.conn.prepare(
            "SELECT id, nome, COALESCE(criado_em, '') FROM traducoes ORDER BY nome COLLATE NOCASE",
        )?;
        let linhas = stmt.query_map([], |r| {
            Ok(TraducaoImportada {
                id: r.get(0)?,
                nome: r.get(1)?,
                criado_em: r.get(2)?,
            })
        })?;
        Ok(linhas.collect::<std::result::Result<Vec<_>, _>>()?)
    }

    /// Importa um pacote local de tradução (#191) e devolve o nome dela.
    ///
    /// Formatos aceitos (sem rede, validação de integridade/contagem):
    /// - objeto `{"nome": "...", "versiculos": [{"livro_id": 1, "capitulo": 1,
    ///   "numero": 1, "texto": "..."}]}` (`abreviacao` no lugar de `livro_id`
    ///   também vale);
    /// - o formato do `KJA.json` embutido: lista de
    ///   `{"abbrev": "Gn", "chapters": [["...", ...], ...]}`.
    ///
    /// O pacote precisa cobrir **todos** os versículos da tradução embutida,
    /// sem duplicidades; arquivo inválido é recusado com erro claro e nada
    /// é gravado. Reimportar o mesmo nome substitui o pacote anterior.
    /// A tradução embutida continua sendo o padrão (`versao_biblia` só muda
    /// quando o usuário escolhe o pacote em Configurações).
    pub fn importar_pacote_traducao(&self, caminho: &Path) -> Result<String> {
        let tamanho = std::fs::metadata(caminho)?.len();
        if tamanho > LIMITE_IMPORTACAO_BYTES {
            return Err(BibliaError::Outro(format!(
                "pacote de tradução muito grande ({tamanho} bytes; máximo {LIMITE_IMPORTACAO_BYTES})"
            )));
        }
        let conteudo = std::fs::read_to_string(caminho)?;
        let documento: Value = serde_json::from_str(&conteudo).map_err(|e| {
            BibliaError::Outro(format!("pacote de tradução inválido: JSON ilegível ({e})"))
        })?;

        // Mapa abreviação (normalizada) → livro_id.
        let mut por_abrev: HashMap<String, i64> = HashMap::new();
        {
            let mut stmt = self.conn.prepare("SELECT id, abreviacao FROM livros")?;
            let linhas =
                stmt.query_map([], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?)))?;
            for linha in linhas {
                let (id, abrev) = linha?;
                por_abrev.insert(normalizar(&abrev), id);
            }
        }
        let resolver_livro = |obj: &serde_json::Map<String, Value>| -> Result<i64> {
            if let Some(id) = obj.get("livro_id").and_then(Value::as_i64) {
                return Ok(id);
            }
            if let Some(abrev) = obj
                .get("abreviacao")
                .or_else(|| obj.get("abbrev"))
                .and_then(Value::as_str)
            {
                return por_abrev.get(&normalizar(abrev)).copied().ok_or_else(|| {
                    BibliaError::Outro(format!(
                        "pacote de tradução inválido: livro '{abrev}' desconhecido"
                    ))
                });
            }
            Err(BibliaError::Outro(
                "pacote de tradução inválido: versículo sem livro_id/abreviacao".into(),
            ))
        };

        let mut nome: Option<String> = None;
        let mut entradas: std::collections::BTreeMap<(i64, i32, i32), String> =
            std::collections::BTreeMap::new();
        let inserir = |livro_id: i64,
                       capitulo: i32,
                       numero: i32,
                       texto: &str,
                       entradas: &mut std::collections::BTreeMap<(i64, i32, i32), String>|
         -> Result<()> {
            let texto = texto.trim();
            if texto.is_empty() {
                return Err(BibliaError::Outro(format!(
                    "pacote de tradução inválido: texto vazio em livro {livro_id}, capítulo {capitulo}, versículo {numero}"
                )));
            }
            if entradas
                .insert((livro_id, capitulo, numero), texto.to_string())
                .is_some()
            {
                return Err(BibliaError::Outro(format!(
                    "pacote de tradução inválido: versículo duplicado (livro {livro_id}, capítulo {capitulo}, versículo {numero})"
                )));
            }
            Ok(())
        };

        match &documento {
            Value::Object(obj) => {
                nome = obj
                    .get("nome")
                    .and_then(Value::as_str)
                    .map(str::trim)
                    .filter(|n| !n.is_empty())
                    .map(str::to_string);
                let lista = obj
                    .get("versiculos")
                    .and_then(Value::as_array)
                    .ok_or_else(|| {
                        BibliaError::Outro(
                            "pacote de tradução inválido: esperado objeto com 'nome' e lista 'versiculos'".into(),
                        )
                    })?;
                for (i, item) in lista.iter().enumerate() {
                    let Some(o) = item.as_object() else {
                        return Err(BibliaError::Outro(format!(
                            "pacote de tradução inválido: versiculos[{i}] não é um objeto"
                        )));
                    };
                    let livro_id = resolver_livro(o)?;
                    let capitulo = o.get("capitulo").and_then(Value::as_i64).ok_or_else(|| {
                        BibliaError::Outro(format!(
                            "pacote de tradução inválido: versiculos[{i}] sem capítulo"
                        ))
                    })? as i32;
                    let numero = o.get("numero").and_then(Value::as_i64).ok_or_else(|| {
                        BibliaError::Outro(format!(
                            "pacote de tradução inválido: versiculos[{i}] sem número"
                        ))
                    })? as i32;
                    let texto = o.get("texto").and_then(Value::as_str).ok_or_else(|| {
                        BibliaError::Outro(format!(
                            "pacote de tradução inválido: versiculos[{i}] sem texto"
                        ))
                    })?;
                    inserir(livro_id, capitulo, numero, texto, &mut entradas)?;
                }
            }
            Value::Array(livros) => {
                for livro in livros {
                    let Some(o) = livro.as_object() else {
                        return Err(BibliaError::Outro(
                            "pacote de tradução inválido: livro não é um objeto".into(),
                        ));
                    };
                    let livro_id = resolver_livro(o)?;
                    let capitulos =
                        o.get("chapters").and_then(Value::as_array).ok_or_else(|| {
                            BibliaError::Outro(
                                "pacote de tradução inválido: livro sem 'chapters'".into(),
                            )
                        })?;
                    for (ci, capitulo) in capitulos.iter().enumerate() {
                        let Some(versos) = capitulo.as_array() else {
                            return Err(BibliaError::Outro(format!(
                                "pacote de tradução inválido: capítulo {} do livro {livro_id} não é uma lista",
                                ci + 1
                            )));
                        };
                        for (vi, verso) in versos.iter().enumerate() {
                            let Some(texto) = verso.as_str() else {
                                return Err(BibliaError::Outro(format!(
                                    "pacote de tradução inválido: versículo {} do capítulo {} do livro {livro_id} não é texto",
                                    vi + 1,
                                    ci + 1
                                )));
                            };
                            inserir(
                                livro_id,
                                (ci + 1) as i32,
                                (vi + 1) as i32,
                                texto,
                                &mut entradas,
                            )?;
                        }
                    }
                }
            }
            _ => {
                return Err(BibliaError::Outro(
                    "pacote de tradução inválido: esperado objeto com 'versiculos' ou lista de livros (formato KJA)".into(),
                ));
            }
        }

        let nome = nome
            .filter(|n| !n.is_empty())
            .or_else(|| {
                caminho
                    .file_stem()
                    .and_then(|s| s.to_str())
                    .map(str::to_string)
            })
            .ok_or_else(|| {
                BibliaError::Outro(
                    "pacote de tradução inválido: sem nome (campo 'nome' ou nome do arquivo)"
                        .into(),
                )
            })?;

        // Integridade/contagem: cobertura exata dos versículos embutidos.
        let esperados: i64 = self
            .conn
            .query_row("SELECT COUNT(*) FROM versiculos", [], |r| r.get(0))?;
        if entradas.len() as i64 != esperados {
            return Err(BibliaError::Outro(format!(
                "pacote de tradução inválido: {nome} tem {} versículos, mas são esperados {esperados} (cobertura completa, sem duplicidades)",
                entradas.len()
            )));
        }
        {
            let mut stmt = self
                .conn
                .prepare("SELECT livro_id, capitulo, numero FROM versiculos")?;
            let linhas = stmt.query_map([], |r| {
                Ok((
                    r.get::<_, i64>(0)?,
                    r.get::<_, i32>(1)?,
                    r.get::<_, i32>(2)?,
                ))
            })?;
            for linha in linhas {
                let chave = linha?;
                if !entradas.contains_key(&chave) {
                    return Err(BibliaError::Outro(format!(
                        "pacote de tradução inválido: falta o versículo livro {}, capítulo {}, versículo {}",
                        chave.0, chave.1, chave.2
                    )));
                }
            }
        }

        let tx = self.conn.unchecked_transaction()?;
        tx.execute(
            "INSERT OR REPLACE INTO traducoes (nome) VALUES (?1)",
            params![nome],
        )?;
        let traducao_id: i64 = tx.query_row(
            "SELECT id FROM traducoes WHERE nome = ?1",
            params![nome],
            |r| r.get(0),
        )?;
        tx.execute(
            "DELETE FROM versiculos_traducao WHERE traducao_id = ?1",
            params![traducao_id],
        )?;
        {
            let mut stmt = tx.prepare(
                "INSERT INTO versiculos_traducao (traducao_id, livro_id, capitulo, numero, texto) \
                 VALUES (?1, ?2, ?3, ?4, ?5)",
            )?;
            for ((livro_id, capitulo, numero), texto) in &entradas {
                stmt.execute(params![traducao_id, livro_id, capitulo, numero, texto])?;
            }
        }
        tx.commit()?;
        Ok(nome)
    }
}
