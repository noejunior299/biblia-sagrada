//! Submódulo de `data::service` (busca), dividido do monolito.
//!
//! Acessa campos e helpers privados do módulo pai (`super`), garantido
//! pela hierarquia de módulos do Rust; nada de estado novo aqui.

use super::*;

impl SqliteBibliaService {
    /// FTS5 com MATCH sanitizado; filtros opcionais; relevância `bm25`.
    ///
    /// **Sem truncamento silencioso** (#60): o antigo `LIMIT 100` fixo foi
    /// removido. Esta função conveniência devolve **todos** os resultados
    /// ordenados por relevância (`ORDER BY bm25`). Para paginação real
    /// (`pagina`/`limite`/`offset`) + `total`, use
    /// [`SqliteBibliaService::buscar_paginado`].
    pub fn buscar(
        &self,
        termo: &str,
        livro_id: Option<i64>,
        testamento: Option<Testamento>,
        exata: bool,
    ) -> Result<Vec<ResultadoBusca>> {
        Ok(self
            .buscar_paginado(
                termo,
                livro_id,
                testamento,
                exata,
                EscopoBusca::Versiculos,
                Paginacao::sem_limite(),
            )?
            .itens)
    }

    /// Busca paginada (#60): `pagina`/`limite`/`offset` + `total` + relevância.
    ///
    /// - `ORDER BY bm25(versiculos_fts)` no FTS5 (`rank`); fallback `LIKE`
    ///   mantém ordem canônica e mesma paginação/`total`.
    /// - `escopo` opcional: `Favoritos`/`Anotacoes`/`Todos` (inclui
    ///   `favoritos`/`anotacoes`) ou `Versiculos`.
    /// - `normalizar` consistente (minúsculas sem diacríticos).
    /// - `limite` configurável (padrão [`crate::data::models::LIMITE_BUSCA_PADRAO`],
    ///   máximo [`crate::data::models::LIMITE_BUSCA_MAXIMO`], `0` = sem limite);
    ///   `offset` explícito sobrepõe `pagina`. Nada é truncado silenciosamente:
    ///   `ResultadoPagina::total` informa o total real.
    #[allow(clippy::too_many_arguments)]
    pub fn buscar_paginado(
        &self,
        termo: &str,
        livro_id: Option<i64>,
        testamento: Option<Testamento>,
        exata: bool,
        escopo: EscopoBusca,
        paginacao: Paginacao,
    ) -> Result<ResultadoPagina> {
        let modo = if exata {
            ModoBusca::FraseExata
        } else {
            ModoBusca::TodasAsPalavras
        };
        self.buscar_paginado_modo(termo, livro_id, testamento, modo, 5, escopo, paginacao)
    }

    /// Busca com modo de combinação (#96): todas, frase exata ou próximas.
    #[allow(clippy::too_many_arguments)]
    pub fn buscar_paginado_modo(
        &self,
        termo: &str,
        livro_id: Option<i64>,
        testamento: Option<Testamento>,
        modo: ModoBusca,
        distancia: u32,
        escopo: EscopoBusca,
        paginacao: Paginacao,
    ) -> Result<ResultadoPagina> {
        let pagina = paginacao.pagina.max(1);
        let offset = paginacao.offset_efetivo();
        let limite = paginacao.limite_efetivo().unwrap_or(0); // 0 = sem limite

        let pagina_vazia = || ResultadoPagina {
            itens: Vec::new(),
            total: 0,
            pagina,
            limite,
            offset,
            total_paginas: 1,
        };

        let consulta = match consulta_fts_modo(termo, modo, distancia) {
            Some(c) => c,
            None => return Ok(pagina_vazia()),
        };

        // Filtros seguros (i64/enums interpolados; MATCH sempre parametrizado).
        let filtros = filtros_busca(livro_id, testamento, escopo);
        let paginacao_sql = paginacao_sql(limite, offset);

        if self.fts {
            let fts = format!(
                "FROM versiculos_fts \
                 JOIN versiculos v ON versiculos_fts.rowid = v.id \
                 JOIN livros l ON v.livro_id = l.id \
                 WHERE versiculos_fts MATCH ?{filtros}"
            );
            // total (sem paginação)
            let sql_total = format!("SELECT COUNT(*) {fts}");
            if let Ok(total) = self
                .conn
                .query_row(&sql_total, params![&consulta], |r| r.get::<_, i64>(0))
            {
                let sql = format!(
                    "SELECT {COLUNAS_BUSCA} {fts} ORDER BY bm25(versiculos_fts){paginacao_sql}"
                );
                if let Ok(itens) = self.executar_busca(&sql, Some(&consulta)) {
                    return Ok(montar_pagina(itens, total, pagina, limite, offset));
                }
            }
            // cai para LIKE se o FTS falhar
        }

        self.buscar_like_paginado(
            termo,
            livro_id,
            testamento,
            modo,
            escopo,
            paginacao_sql,
            pagina,
            limite,
            offset,
        )
    }

    /// Fallback `LIKE` (sem FTS5) com `normalizar` + paginação + `total` (#60).
    #[allow(clippy::too_many_arguments)]
    fn buscar_like_paginado(
        &self,
        termo: &str,
        livro_id: Option<i64>,
        testamento: Option<Testamento>,
        modo: ModoBusca,
        escopo: EscopoBusca,
        paginacao_sql: String,
        pagina: u32,
        limite: u32,
        offset: u32,
    ) -> Result<ResultadoPagina> {
        let partes: Vec<String> = if modo == ModoBusca::FraseExata {
            let t = termo.trim();
            if t.is_empty() {
                return Ok(ResultadoPagina {
                    itens: Vec::new(),
                    total: 0,
                    pagina,
                    limite,
                    offset,
                    total_paginas: 1,
                });
            }
            vec![normalizar(t)]
        } else {
            palavras(termo)
                .into_iter()
                .map(|p| normalizar(&p))
                .collect()
        };
        if partes.is_empty() {
            return Ok(ResultadoPagina {
                itens: Vec::new(),
                total: 0,
                pagina,
                limite,
                offset,
                total_paginas: 1,
            });
        }

        let filtros = filtros_busca(livro_id, testamento, escopo);
        let mut onde = String::from("WHERE 1=1");
        for parte in &partes {
            let padrao = literal_sql(&format!("%{}%", escapar_like(parte)));
            onde.push_str(&format!(
                " AND normalizar(v.texto) LIKE {padrao} ESCAPE '\\'"
            ));
        }
        onde.push_str(&filtros);

        let from = format!("FROM versiculos v JOIN livros l ON v.livro_id = l.id {onde}");
        let total: i64 = self
            .conn
            .query_row(&format!("SELECT COUNT(*) {from}"), [], |r| r.get(0))?;
        let sql = format!(
            "SELECT {COLUNAS_BUSCA} {from} ORDER BY l.ordem, v.capitulo, v.numero{paginacao_sql}"
        );
        let itens = self.executar_busca(&sql, None)?;
        Ok(montar_pagina(itens, total, pagina, limite, offset))
    }

    /// Busca em **anotações** (#60): `normalizar` consistente + paginação + `total`.
    ///
    /// Casa com `titulo`, `conteudo`, `texto` do versículo e `livro_nome`
    /// (normalizados, sem acento/minúsculas). Devolve o versículo anotado
    /// como `ResultadoBusca`. `total` = versículos distintos que casam.
    pub fn buscar_anotacoes(&self, termo: &str, paginacao: Paginacao) -> Result<ResultadoPagina> {
        let needle = normalizar(termo.trim());
        let pagina = paginacao.pagina.max(1);
        let offset = paginacao.offset_efetivo();
        let limite = paginacao.limite_efetivo().unwrap_or(0);
        if needle.is_empty() {
            return Ok(ResultadoPagina {
                itens: Vec::new(),
                total: 0,
                pagina,
                limite,
                offset,
                total_paginas: 1,
            });
        }
        let padrao = literal_sql(&format!("%{}%", escapar_like(&needle)));
        let casam_like = format!(
            "SELECT a.versiculo_id FROM anotacoes a \
             JOIN versiculos v ON a.versiculo_id = v.id \
             JOIN livros l ON v.livro_id = l.id \
             WHERE normalizar(a.titulo) LIKE {padrao} ESCAPE '\\' \
             OR normalizar(a.conteudo) LIKE {padrao} ESCAPE '\\' \
             OR normalizar(v.texto) LIKE {padrao} ESCAPE '\\' \
             OR normalizar(l.nome) LIKE {padrao} ESCAPE '\\'"
        );

        // #96: com FTS5, casa título/conteúdo pelo índice e o resto por LIKE;
        // a UNION deduplica por versículo.
        let consulta = palavras(termo)
            .iter()
            .map(|p| normalizar(p).replace('"', "\"\""))
            .collect::<Vec<_>>()
            .join(" AND ");
        let (casam, parametro): (String, Option<String>) = if self.fts && !consulta.is_empty() {
            (
                format!(
                    "SELECT a.versiculo_id FROM anotacoes a \
                     JOIN anotacoes_fts f ON f.rowid = a.id \
                     WHERE anotacoes_fts MATCH ?1 UNION {casam_like}"
                ),
                Some(consulta),
            )
        } else {
            (casam_like, None)
        };

        let sql_total = format!("SELECT COUNT(*) FROM ({casam})");
        let total: i64 = match &parametro {
            Some(c) => self.conn.query_row(&sql_total, params![c], |r| r.get(0))?,
            None => self.conn.query_row(&sql_total, [], |r| r.get(0))?,
        };
        let paginacao_sql = paginacao_sql(limite, offset);
        let sql = format!(
            "SELECT {COLUNAS_BUSCA} FROM versiculos v JOIN livros l ON v.livro_id = l.id \
             WHERE v.id IN ({casam}) ORDER BY l.ordem, v.capitulo, v.numero{paginacao_sql}"
        );
        let itens = self.executar_busca(&sql, parametro.as_deref())?;
        Ok(montar_pagina(itens, total, pagina, limite, offset))
    }

    /// Busca em **favoritos** (#60): `normalizar` consistente + paginação + `total`.
    pub fn buscar_favoritos(&self, termo: &str, paginacao: Paginacao) -> Result<ResultadoPagina> {
        let needle = normalizar(termo.trim());
        let pagina = paginacao.pagina.max(1);
        let offset = paginacao.offset_efetivo();
        let limite = paginacao.limite_efetivo().unwrap_or(0);
        if needle.is_empty() {
            return Ok(ResultadoPagina {
                itens: Vec::new(),
                total: 0,
                pagina,
                limite,
                offset,
                total_paginas: 1,
            });
        }
        let padrao = literal_sql(&format!("%{}%", escapar_like(&needle)));
        let onde = format!(
            "WHERE normalizar(v.texto) LIKE {padrao} ESCAPE '\\' \
             OR normalizar(l.nome) LIKE {padrao} ESCAPE '\\' \
             OR normalizar(l.abreviacao) LIKE {padrao} ESCAPE '\\'"
        );
        let from = format!(
            "FROM favoritos f \
             JOIN versiculos v ON f.versiculo_id = v.id \
             JOIN livros l ON v.livro_id = l.id {onde}"
        );
        let total: i64 = self
            .conn
            .query_row(&format!("SELECT COUNT(*) {from}"), [], |r| r.get(0))?;
        let paginacao_sql = paginacao_sql(limite, offset);
        let sql = format!(
            "SELECT {COLUNAS_BUSCA} {from} ORDER BY l.ordem, v.capitulo, v.numero{paginacao_sql}"
        );
        let itens = self.executar_busca(&sql, None)?;
        Ok(montar_pagina(itens, total, pagina, limite, offset))
    }

    fn executar_busca(&self, sql: &str, consulta: Option<&str>) -> Result<Vec<ResultadoBusca>> {
        let mut stmt = self.conn.prepare(sql)?;
        let mut linhas = match consulta {
            Some(c) => stmt.query(params![c])?,
            None => stmt.query([])?,
        };
        let mut resultados = Vec::new();
        while let Some(r) = linhas.next()? {
            resultados.push(ResultadoBusca {
                versiculo_id: r.get(0)?,
                livro_nome: r.get(1)?,
                abreviacao: r.get(2)?,
                capitulo: r.get(3)?,
                versiculo_numero: r.get(4)?,
                texto: r.get(5)?,
                testamento: parse_testamento(&r.get::<_, String>(6)?),
            });
        }
        Ok(resultados)
    }

    /// Busca por referência (ex.: `Gn 5,2`, `Gênesis capítulo 5 versículo 2`).
    /// Com apenas um número devolve os versículos do capítulo (`Gn 1`).
    /// Aceita até 10 resultados em ordem canônica; termo inválido => lista vazia.
    pub fn buscar_por_referencia(&self, termo: &str) -> Result<Vec<ResultadoBusca>> {
        let normalizado = normalizar(termo);
        let tokens: Vec<String> = normalizado
            .split(|c: char| !c.is_alphanumeric())
            .filter(|t| !t.is_empty())
            .map(|t| t.to_string())
            .collect();
        // "Jo" (João) e "Jó" (Jó) colidem ao remover acentos. Guarde também
        // a forma exata, sem normalização, para desempatar.
        let tokens_exatos: Vec<String> = termo
            .split(|c: char| !c.is_alphanumeric())
            .filter(|t| !t.is_empty())
            .map(|t| t.to_lowercase())
            .collect();
        let mut exatas: HashMap<String, i64> = HashMap::new();
        if tokens.is_empty() {
            return Ok(Vec::new());
        }

        // chave normalizada -> (id do livro, prioridade: abreviação > nome > alias)
        let mut chaves: HashMap<String, (i64, u8)> = HashMap::new();
        for livro in self.livros()? {
            exatas.insert(livro.abreviacao.to_lowercase(), livro.id);
            exatas.insert(livro.nome.to_lowercase(), livro.id);
            registrar_chave(&mut chaves, normalizar(&livro.abreviacao), livro.id, 3);
            registrar_chave(&mut chaves, normalizar(&livro.nome), livro.id, 2);
        }
        for (alias, alvo) in ALIASES_REFERENCIA {
            if let Some(&(id, _)) = chaves.get(*alvo) {
                registrar_chave(&mut chaves, (*alias).to_string(), id, 1);
            }
        }

        // Casa a sequência mais longa de tokens; em empate, a abreviação exata
        // tem prioridade sobre nome completo/alias.
        let mut livro: Option<(usize, i64, u8)> = None; // (fim exclusivo, id, prioridade)
        'busca: for ini in 0..tokens.len() {
            for fim in (ini + 1..=tokens.len()).rev() {
                if fim <= tokens_exatos.len() {
                    let exato = tokens_exatos[ini..fim].join(" ");
                    if let Some(&id) = exatas.get(&exato) {
                        livro = Some((fim, id, 4));
                        break 'busca;
                    }
                }
                let candidato = tokens[ini..fim].join(" ");
                if let Some(&(id, prioridade)) = chaves.get(&candidato) {
                    if livro.is_none_or(|(_, _, atual)| prioridade > atual) {
                        livro = Some((fim, id, prioridade));
                    }
                    break 'busca;
                }
            }
        }
        let (fim, livro_id, _) = match livro {
            Some(v) => v,
            None => return Ok(Vec::new()),
        };

        let mut numeros: Vec<i32> = Vec::with_capacity(2);
        for token in &tokens[fim..] {
            if PALAVRAS_REFERENCIA.contains(&token.as_str()) {
                continue;
            }
            if let Ok(n) = token.parse::<i32>() {
                if numeros.len() < 2 {
                    numeros.push(n);
                }
            }
        }
        // Um número só é capítulo (`Gn 1`, `Gênesis capítulo 1`); com dois,
        // o segundo é o versículo. Números não positivos invalidam a referência.
        let capitulo = match numeros.first() {
            Some(&n) if n > 0 => n,
            _ => return Ok(Vec::new()),
        };
        if numeros.get(1).is_some_and(|&n| n <= 0) {
            return Ok(Vec::new());
        }
        let filtro_versiculo = numeros
            .get(1)
            .map(|n| format!(" AND v.numero = {n}"))
            .unwrap_or_default();

        // Valores são i32/i64 obtidos do próprio banco/parser: seguros na SQL.
        let sql = format!(
            "SELECT {COLUNAS_BUSCA} FROM versiculos v \
             JOIN livros l ON v.livro_id = l.id \
             WHERE v.livro_id = {livro_id} AND v.capitulo = {capitulo}{filtro_versiculo} \
             ORDER BY l.ordem, v.capitulo, v.numero LIMIT 10"
        );
        self.executar_busca(&sql, None)
    }
}
