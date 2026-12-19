//! Submódulo de `data::service` (exportacao), dividido do monolito.
//!
//! Acessa campos e helpers privados do módulo pai (`super`), garantido
//! pela hierarquia de módulos do Rust; nada de estado novo aqui.

use super::*;

impl SqliteBibliaService {
    /// Exporta favoritos, anotações, configurações e histórico como JSON legível.
    /// A chave `schema_versao` permite validar o arquivo na importação (#23).
    pub fn exportar(&self, caminho: &Path) -> Result<()> {
        let favoritos: Vec<Value> = self
            .favoritos()?
            .into_iter()
            .map(|f| {
                json!({
                    "id": f.id,
                    "versiculo_id": f.versiculo_id,
                    "criado_em": f.criado_em,
                    "livro_nome": f.livro_nome,
                    "abreviacao": f.abreviacao,
                    "capitulo": f.capitulo,
                    "versiculo_numero": f.versiculo_numero,
                    "texto": f.texto,
                    "testamento": f.testamento.as_str(),
                    "cor": f.cor,
                    "tags": f.tags,
                })
            })
            .collect();
        let anotacoes: Vec<Value> = self
            .anotacoes()?
            .into_iter()
            .map(|a| {
                json!({
                    "id": a.id,
                    "versiculo_id": a.versiculo_id,
                    "titulo": a.titulo,
                    "conteudo": a.conteudo,
                    "criado_em": a.criado_em,
                    "atualizado_em": a.atualizado_em,
                    "livro_nome": a.livro_nome,
                    "abreviacao": a.abreviacao,
                    "capitulo": a.capitulo,
                    "versiculo_numero": a.versiculo_numero,
                    "texto": a.texto,
                    "tags": a.tags,
                })
            })
            .collect();
        let historico: Vec<Value> = {
            let mut stmt = self.conn.prepare(
                "SELECT id, livro_id, capitulo, acessado_em FROM historico_leitura \
                 ORDER BY acessado_em DESC, id DESC",
            )?;
            let linhas = stmt.query_map([], |r| {
                Ok(json!({
                    "id": r.get::<_, i64>(0)?,
                    "livro_id": r.get::<_, i64>(1)?,
                    "capitulo": r.get::<_, i32>(2)?,
                    "acessado_em": r.get::<_, String>(3)?,
                }))
            })?;
            linhas.collect::<std::result::Result<Vec<_>, _>>()?
        };
        let historico_versiculos: Vec<Value> = {
            let mut stmt = self.conn.prepare(
                "SELECT id, versiculo_id, acessado_em FROM historico_versiculos \
                 ORDER BY acessado_em DESC, id DESC",
            )?;
            let linhas = stmt.query_map([], |r| {
                Ok(json!({
                    "id": r.get::<_, i64>(0)?,
                    "versiculo_id": r.get::<_, i64>(1)?,
                    "acessado_em": r.get::<_, String>(2)?,
                }))
            })?;
            linhas.collect::<std::result::Result<Vec<_>, _>>()?
        };
        // #120: capítulos marcados como lidos faziam parte do progresso,
        // mas não viajavam no export (sumiam no round-trip).
        let capitulos_lidos: Vec<Value> = {
            let mut stmt = self.conn.prepare(
                "SELECT livro_id, capitulo FROM capitulos_lidos ORDER BY livro_id, capitulo",
            )?;
            let linhas = stmt.query_map([], |r| {
                Ok(json!({
                    "livro_id": r.get::<_, i64>(0)?,
                    "capitulo": r.get::<_, i32>(1)?,
                }))
            })?;
            linhas.collect::<std::result::Result<Vec<_>, _>>()?
        };

        // #173: tempo de leitura por dia (schema v6) viaja no export.
        let tempo_leitura: serde_json::Map<String, Value> = {
            let mut stmt = self
                .conn
                .prepare("SELECT dia, segundos FROM tempo_leitura_dia ORDER BY dia")?;
            let linhas =
                stmt.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)?)))?;
            let mut mapa = serde_json::Map::new();
            for linha in linhas {
                let (dia, segundos) = linha?;
                mapa.insert(dia, json!(segundos));
            }
            mapa
        };

        let cfg = self.configuracoes()?;
        let documento = json!({
            "schema_versao": VERSAO_EXPORTACAO,
            "schema_version": VERSAO_EXPORTACAO,
            "favoritos": favoritos,
            "anotacoes": anotacoes,
            "historico": historico,
            "historico_versiculos": historico_versiculos,
            "capitulos_lidos": capitulos_lidos,
            "tempo_leitura": tempo_leitura,
            "marcadores_trecho": self.exportar_marcadores_trecho()?,
            "planos_leitura": self.exportar_planos()?,
            "configuracoes": {
                "tema": tema_para_str(cfg.tema),
                "tamanho_fonte": tamanho_para_str(cfg.tamanho_fonte),
                "familia_fonte": familia_para_str(cfg.familia_fonte),
                "mostrar_numeros": cfg.mostrar_numeros,
                "versao_biblia": cfg.versao_biblia,
                "backup_automatico": cfg.backup_automatico,
                "notificacao_versiculo_dia": cfg.notificacao_versiculo_dia,
                "notificacao_plano": cfg.notificacao_plano,
                "formato_exportacao": cfg.formato_exportacao,
                // #120: restantes de `Configuracoes` que ficavam de fora.
                "reduce_motion": cfg.reduce_motion,
                "escala_global": cfg.escala_global,
                "busca_limite": cfg.busca_limite,
                "busca_escopo": cfg.busca_escopo,
                "atalho_proximo_capitulo": cfg.atalho_proximo_capitulo,
                "atalho_capitulo_anterior": cfg.atalho_capitulo_anterior,
            },
        });
        let conteudo = serde_json::to_string_pretty(&documento)?;
        std::fs::write(caminho, conteudo)?;
        Ok(())
    }

    /// Marcadores por trecho para exportação (#108).
    fn exportar_marcadores_trecho(&self) -> Result<Vec<Value>> {
        Ok(self
            .marcadores_trecho_todos()?
            .into_iter()
            .map(|t| {
                json!({
                    "id": t.id,
                    "livro_id": t.livro_id,
                    "livro_nome": t.livro_nome,
                    "abreviacao": t.abreviacao,
                    "capitulo": t.capitulo,
                    "versiculo_inicio": t.versiculo_inicio,
                    "versiculo_fim": t.versiculo_fim,
                    "cor": t.cor,
                    "nota": t.nota,
                    "criado_em": t.criado_em,
                })
            })
            .collect())
    }

    /// Planos de leitura + itens + progresso para exportação (#59).
    fn exportar_planos(&self) -> Result<Vec<Value>> {
        let planos = self.planos()?;
        let mut out = Vec::with_capacity(planos.len());
        for p in planos {
            let itens: Vec<Value> = self
                .plano_itens(p.id, None)?
                .into_iter()
                .map(|it| {
                    json!({
                        "dia": it.dia,
                        "livro_id": it.livro_id,
                        "capitulo": it.capitulo,
                        "livro_nome": it.livro_nome,
                        "abreviacao": it.abreviacao,
                        "concluido": it.concluido,
                    })
                })
                .collect();
            let mut stmt = self.conn.prepare(
                "SELECT dia, livro_id, capitulo, concluido_em FROM plano_progresso \
                 WHERE plano_id = ?1 ORDER BY dia, livro_id, capitulo",
            )?;
            let progresso: Vec<Value> = stmt
                .query_map(params![p.id], |r| {
                    Ok(json!({
                        "dia": r.get::<_, i32>(0)?,
                        "livro_id": r.get::<_, i64>(1)?,
                        "capitulo": r.get::<_, i32>(2)?,
                        "concluido_em": r.get::<_, String>(3)?,
                    }))
                })?
                .collect::<std::result::Result<Vec<_>, _>>()?;
            // #120: pausa/repetição do plano não viajavam no export.
            let (pausado, pausado_em, repetir) = self.estado_calendario_plano(p.id)?;
            out.push(json!({
                "id": p.id,
                "slug": p.slug,
                "nome": p.nome,
                "descricao": p.descricao,
                "embutido": p.embutido,
                "total_dias": p.total_dias,
                "inicio": p.inicio,
                "criado_em": p.criado_em,
                "pausado": pausado,
                "pausado_em": pausado_em,
                "repetir": repetir,
                "itens": itens,
                "progresso": progresso,
            }));
        }
        Ok(out)
    }

    /// Linhas legíveis de favoritos e anotações, com referências em pt-BR (#31).
    pub(super) fn linhas_relatorio(&self) -> Result<Vec<String>> {
        let mut linhas = Vec::new();
        for favorito in self.favoritos()? {
            let mut meta: Vec<String> = Vec::new();
            if let Some(cor) = favorito.cor.as_deref() {
                meta.push(format!("marcador: {cor}"));
            }
            if !favorito.tags.is_empty() {
                meta.push(format!("tags: {}", favorito.tags.join(", ")));
            }
            let sufixo = if meta.is_empty() {
                String::new()
            } else {
                format!(" [{}]", meta.join(" · "))
            };
            linhas.push(format!(
                "{} — {}{}",
                crate::util::referencia(
                    &favorito.abreviacao,
                    favorito.capitulo,
                    favorito.versiculo_numero
                ),
                favorito.texto,
                sufixo
            ));
        }
        for anotacao in self.anotacoes()? {
            let sufixo = if anotacao.tags.is_empty() {
                String::new()
            } else {
                format!(" [tags: {}]", anotacao.tags.join(", "))
            };
            linhas.push(format!(
                "{} — {}: {}{}",
                crate::util::referencia(
                    &anotacao.abreviacao,
                    anotacao.capitulo,
                    anotacao.versiculo_numero
                ),
                anotacao.titulo,
                anotacao.conteudo,
                sufixo
            ));
        }
        // #108: marcadores por trecho.
        for trecho in self.marcadores_trecho_todos()? {
            let mut meta: Vec<String> = Vec::new();
            if let Some(cor) = trecho.cor.as_deref() {
                meta.push(format!("marcador: {cor}"));
            }
            if !trecho.nota.trim().is_empty() {
                meta.push(format!("nota: {}", trecho.nota.trim()));
            }
            let sufixo = if meta.is_empty() {
                String::new()
            } else {
                format!(" [{}]", meta.join(" · "))
            };
            linhas.push(format!(
                "{}–{} — trecho{}",
                crate::util::referencia(
                    &trecho.abreviacao,
                    trecho.capitulo,
                    trecho.versiculo_inicio
                ),
                trecho.versiculo_fim,
                sufixo
            ));
        }
        Ok(linhas)
    }

    /// Exporta favoritos e anotações em texto simples (#31).
    pub fn exportar_txt(&self, caminho: &Path) -> Result<()> {
        crate::data::export::escrever_txt(
            caminho,
            "Bíblia Sagrada — favoritos e anotações",
            &self.linhas_relatorio()?,
        )
    }

    /// Exporta favoritos e anotações em PDF de uma página (#31).
    pub fn exportar_pdf(&self, caminho: &Path) -> Result<()> {
        crate::data::export::escrever_pdf(
            caminho,
            "Biblia Sagrada - favoritos e anotacoes",
            &self.linhas_relatorio()?,
        )
    }

    /// Exporta um capítulo inteiro em PDF, com linhas `N — texto` (#41/#31).
    pub fn exportar_capitulo_pdf(
        &self,
        livro_id: i64,
        capitulo: i32,
        caminho: &Path,
    ) -> Result<()> {
        let nome: Option<String> = self
            .conn
            .query_row(
                "SELECT nome FROM livros WHERE id = ?1",
                params![livro_id],
                |r| r.get(0),
            )
            .optional()?;
        let titulo = match nome {
            Some(nome) => format!("{nome} {capitulo}"),
            None => format!("Biblia Sagrada - capitulo {capitulo}"),
        };
        let linhas: Vec<String> = self
            .versiculos(livro_id, capitulo)?
            .iter()
            .map(|v| format!("{} — {}", v.numero, v.texto))
            .collect();
        crate::data::export::escrever_pdf(caminho, &titulo, &linhas)
    }

    /// Faz um backup íntegro em `backups/` com timestamp e rotação de
    /// `backup::RETENCAO_BACKUPS` arquivos (#31/#51). **Não usa `fs::copy`**:
    /// delega a `data::backup` (checkpoint `wal_checkpoint(TRUNCATE)` +
    /// `VACUUM INTO` + `PRAGMA integrity_check` + temp + rename atômico +
    /// rotação que preserva íntegro). Retorna `None` quando não há `biblia.db`.
    pub fn fazer_backup_automatico(&self) -> Result<Option<std::path::PathBuf>> {
        let Some(dir) = dirs::data_local_dir() else {
            return Ok(None);
        };
        let dir = dir.join("biblia-sagrada");
        let origem = dir.join("biblia.db");
        if !origem.exists() {
            return Ok(None);
        }
        let backups = dir.join("backups");
        let destino = crate::data::backup::fazer_backup(
            &self.conn,
            &backups,
            crate::data::backup::RETENCAO_BACKUPS,
        )?;
        Ok(Some(destino))
    }

    /// Lista backups `biblia-*.db`, do mais antigo ao mais novo (#51).
    pub fn listar_backups(&self) -> Result<Vec<std::path::PathBuf>> {
        let Some(dir) = dirs::data_local_dir() else {
            return Ok(Vec::new());
        };
        crate::data::backup::listar_backups(&dir.join("biblia-sagrada").join("backups"))
    }

    /// Valida um backup (existe + `integrity_check`) sem modificar nada (#146).
    pub fn validar_backup(&self, backup: &Path) -> Result<()> {
        crate::data::backup::validar_backup(backup)
    }

    /// Restaura o banco a partir de um backup (#146).
    ///
    /// Faz antes um backup automático do estado atual (para poder voltar),
    /// fecha a conexão, restaura por rename atômico (`backup::restaurar_backup`)
    /// e reabre o banco no lugar. Em banco temporário (sem arquivo) devolve
    /// erro claro — não há `biblia.db` para trocar.
    pub fn restaurar_de_backup(&mut self, backup: &Path) -> Result<()> {
        let caminho = caminho_padrao()?;
        if !caminho.exists() {
            return Err(BibliaError::Outro(
                "não há banco em arquivo para restaurar (modo temporário)".into(),
            ));
        }
        // Snapshot do estado atual antes de trocar o arquivo (#146).
        self.fazer_backup_automatico()?;
        self.validar_backup(backup)?;
        // Fecha a conexão: o rename atômico não pode ocorrer com o banco aberto.
        let _ = self.conn.execute_batch("PRAGMA wal_checkpoint(TRUNCATE);");
        let antiga = std::mem::replace(&mut self.conn, Connection::open_in_memory()?);
        drop(antiga);
        crate::data::backup::restaurar_backup(backup, &caminho)?;
        // `Self` implementa `Drop`: trocar os campos via `swap` (sem mover).
        let mut reaberto = Self::open_path(&caminho)?;
        std::mem::swap(&mut self.conn, &mut reaberto.conn);
        std::mem::swap(&mut self.fts, &mut reaberto.fts);
        self.ultimo_registrado
            .set(reaberto.ultimo_registrado.take());
        std::mem::swap(&mut self.importacao, &mut reaberto.importacao);
        Ok(())
    }

    /// Importa um arquivo produzido por [`Self::exportar`] (#23).
    ///
    /// Valida a versão do schema (exports sem a chave são tratados como
    /// versão 1) e substitui favoritos, anotações, configurações e histórico
    /// em uma única transação, com rollback em qualquer erro. O texto
    /// bíblico nunca é apagado.
    pub fn importar(&self, caminho: &Path) -> Result<()> {
        self.importar_seletivo(caminho, &ImportacaoOpcoes::tudo())
    }

    /// Importação seletiva (#188): só as seções marcadas em `opcoes` são
    /// substituídas; as demais ficam intactas. Tudo marcado equivale a
    /// [`Self::importar`]. A transação é única: erro em qualquer seção
    /// marcada reverte todas (rollback por seção/importação).
    pub fn importar_seletivo(&self, caminho: &Path, opcoes: &ImportacaoOpcoes) -> Result<()> {
        // #159: recusar arquivos gigantes antes de ler tudo para a memória.
        let tamanho = std::fs::metadata(caminho)?.len();
        if tamanho > LIMITE_IMPORTACAO_BYTES {
            return Err(BibliaError::Outro(format!(
                "arquivo de importação muito grande ({tamanho} bytes; máximo {LIMITE_IMPORTACAO_BYTES})"
            )));
        }
        let conteudo = std::fs::read_to_string(caminho)?;
        let documento: Value = serde_json::from_str(&conteudo)?;
        let objeto = documento.as_object().ok_or_else(|| {
            BibliaError::Outro("arquivo de importação deve ser um objeto JSON".into())
        })?;
        let versao = versao_exportacao(objeto)?;
        // Retrocompat (#58): versão 1 continua válida; versão atual = VERSAO_EXPORTACAO.
        if versao == 0 || versao > VERSAO_EXPORTACAO {
            return Err(BibliaError::Outro(format!(
                "versão de schema {versao} não suportada (esperada 1..={VERSAO_EXPORTACAO})"
            )));
        }

        let tx = self.conn.unchecked_transaction()?;
        // #188: só limpa as seções marcadas; importar tudo limpa como antes
        // (inclusive a tabela compartilhada de tags).
        if opcoes.favoritos && opcoes.anotacoes {
            tx.execute("DELETE FROM favorito_tags", [])?;
            tx.execute("DELETE FROM anotacao_tags", [])?;
            tx.execute("DELETE FROM tags", [])?;
        } else if opcoes.favoritos {
            tx.execute("DELETE FROM favorito_tags", [])?;
        } else if opcoes.anotacoes {
            tx.execute("DELETE FROM anotacao_tags", [])?;
        }
        if opcoes.favoritos {
            tx.execute("DELETE FROM favoritos", [])?;
        }
        if opcoes.anotacoes {
            tx.execute("DELETE FROM anotacoes", [])?;
            tx.execute("DELETE FROM marcadores_trecho", [])?;
        }
        if opcoes.historico {
            tx.execute("DELETE FROM historico_leitura", [])?;
            tx.execute("DELETE FROM historico_versiculos", [])?;
        }

        if opcoes.favoritos {
            for (i, item) in lista(&documento, "favoritos")?.iter().enumerate() {
                let ctx = format!("favoritos[{i}]");
                let obj = item
                    .as_object()
                    .ok_or_else(|| BibliaError::Outro(format!("{ctx}: esperado um objeto")))?;
                let versiculo_id = campo_id(obj, "versiculo_id", &ctx)?;
                existe_versiculo(&tx, versiculo_id, &ctx)?;
                let cor = obj
                    .get("cor")
                    .and_then(Value::as_str)
                    .map(str::trim)
                    .filter(|c| !c.is_empty());
                tx.execute(
                    "INSERT OR REPLACE INTO favoritos (id, versiculo_id, criado_em, cor) \
                 VALUES (?1, ?2, COALESCE(?3, CURRENT_TIMESTAMP), ?4)",
                    params![
                        obj.get("id").and_then(Value::as_i64),
                        versiculo_id,
                        obj.get("criado_em").and_then(Value::as_str),
                        cor,
                    ],
                )?;
                let favorito_id = tx.last_insert_rowid();
                // Tags: aceita lista de strings; ausente em exports v1 => sem tags.
                if let Some(tags) = obj.get("tags").and_then(Value::as_array) {
                    for tag in tags {
                        let Some(tag) = tag.as_str() else { continue };
                        let tag = tag.trim();
                        if tag.is_empty() {
                            continue;
                        }
                        tx.execute(
                            "INSERT OR IGNORE INTO tags (nome) VALUES (?1)",
                            params![tag],
                        )?;
                        let tag_id: i64 = tx.query_row(
                            "SELECT id FROM tags WHERE nome = ?1 COLLATE NOCASE",
                            params![tag],
                            |r| r.get(0),
                        )?;
                        tx.execute(
                        "INSERT OR IGNORE INTO favorito_tags (favorito_id, tag_id) VALUES (?1, ?2)",
                        params![favorito_id, tag_id],
                    )?;
                    }
                }
            }
        } // opcoes.favoritos

        if opcoes.anotacoes {
            for (i, item) in lista(&documento, "anotacoes")?.iter().enumerate() {
                let ctx = format!("anotacoes[{i}]");
                let obj = item
                    .as_object()
                    .ok_or_else(|| BibliaError::Outro(format!("{ctx}: esperado um objeto")))?;
                let versiculo_id = campo_id(obj, "versiculo_id", &ctx)?;
                existe_versiculo(&tx, versiculo_id, &ctx)?;
                let titulo = campo_texto(obj, "titulo", &ctx)?;
                let conteudo = campo_texto(obj, "conteudo", &ctx)?;
                tx.execute(
                    "INSERT OR REPLACE INTO anotacoes \
                 (id, versiculo_id, titulo, conteudo, criado_em, atualizado_em) \
                 VALUES (?1, ?2, ?3, ?4, COALESCE(?5, CURRENT_TIMESTAMP), \
                 COALESCE(?6, CURRENT_TIMESTAMP))",
                    params![
                        obj.get("id").and_then(Value::as_i64),
                        versiculo_id,
                        titulo,
                        conteudo,
                        obj.get("criado_em").and_then(Value::as_str),
                        obj.get("atualizado_em").and_then(Value::as_str),
                    ],
                )?;
                // #103: tags opcionais (retrocompatível com exports antigos).
                let anotacao_id = tx.last_insert_rowid();
                if let Some(tags) = obj.get("tags").and_then(Value::as_array) {
                    for tag in tags.iter().filter_map(Value::as_str) {
                        tx.execute(
                            "INSERT OR IGNORE INTO tags (nome) VALUES (?1)",
                            params![tag],
                        )?;
                        tx.execute(
                            "INSERT OR IGNORE INTO anotacao_tags (anotacao_id, tag_id) \
                         SELECT ?1, id FROM tags WHERE nome = ?2 COLLATE NOCASE",
                            params![anotacao_id, tag],
                        )?;
                    }
                }
            }

            // #108: marcadores por trecho; ausente em exports antigos => nenhum.
            for (i, item) in lista(&documento, "marcadores_trecho")?.iter().enumerate() {
                let ctx = format!("marcadores_trecho[{i}]");
                let obj = item
                    .as_object()
                    .ok_or_else(|| BibliaError::Outro(format!("{ctx}: esperado um objeto")))?;
                let livro_id = campo_id(obj, "livro_id", &ctx)?;
                let capitulo = campo_id(obj, "capitulo", &ctx)?;
                let inicio = campo_id(obj, "versiculo_inicio", &ctx)?;
                let fim = campo_id(obj, "versiculo_fim", &ctx)?;
                if capitulo < 1 || inicio < 1 || fim < inicio {
                    return Err(BibliaError::Outro(format!(
                        "{ctx}: intervalo inválido {inicio}–{fim} no capítulo {capitulo}"
                    )));
                }
                let existe: i64 = tx.query_row(
                    "SELECT EXISTS(SELECT 1 FROM livros WHERE id = ?1)",
                    params![livro_id],
                    |r| r.get(0),
                )?;
                if existe == 0 {
                    return Err(BibliaError::Outro(format!(
                        "{ctx}: livro {livro_id} não existe"
                    )));
                }
                let cor = obj
                    .get("cor")
                    .and_then(Value::as_str)
                    .map(str::trim)
                    .filter(|c| !c.is_empty());
                let nota = obj.get("nota").and_then(Value::as_str).unwrap_or("");
                tx.execute(
                    "INSERT OR REPLACE INTO marcadores_trecho \
                 (id, livro_id, capitulo, versiculo_inicio, versiculo_fim, cor, nota, criado_em) \
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, COALESCE(?8, CURRENT_TIMESTAMP))",
                    params![
                        obj.get("id").and_then(Value::as_i64),
                        livro_id,
                        capitulo,
                        inicio,
                        fim,
                        cor,
                        nota,
                        obj.get("criado_em").and_then(Value::as_str),
                    ],
                )?;
            }
        } // opcoes.anotacoes (+ marcadores por trecho)

        if opcoes.historico {
            for (i, item) in lista(&documento, "historico")?.iter().enumerate() {
                let ctx = format!("historico[{i}]");
                let obj = item
                    .as_object()
                    .ok_or_else(|| BibliaError::Outro(format!("{ctx}: esperado um objeto")))?;
                let livro_id = campo_id(obj, "livro_id", &ctx)?;
                let capitulo = campo_id(obj, "capitulo", &ctx)?;
                let existe: i64 = tx.query_row(
                    "SELECT EXISTS(SELECT 1 FROM livros WHERE id = ?1)",
                    params![livro_id],
                    |r| r.get(0),
                )?;
                if existe == 0 {
                    return Err(BibliaError::Outro(format!(
                        "{ctx}: livro {livro_id} não existe"
                    )));
                }
                tx.execute(
                    "INSERT OR REPLACE INTO historico_leitura \
                 (id, livro_id, capitulo, acessado_em) \
                 VALUES (?1, ?2, ?3, COALESCE(?4, CURRENT_TIMESTAMP))",
                    params![
                        obj.get("id").and_then(Value::as_i64),
                        livro_id,
                        capitulo,
                        obj.get("acessado_em").and_then(Value::as_str),
                    ],
                )?;
            }

            for (i, item) in lista(&documento, "historico_versiculos")?
                .iter()
                .enumerate()
            {
                let ctx = format!("historico_versiculos[{i}]");
                let obj = item
                    .as_object()
                    .ok_or_else(|| BibliaError::Outro(format!("{ctx}: esperado um objeto")))?;
                let versiculo_id = campo_id(obj, "versiculo_id", &ctx)?;
                existe_versiculo(&tx, versiculo_id, &ctx)?;
                tx.execute(
                    "INSERT OR REPLACE INTO historico_versiculos \
                 (id, versiculo_id, acessado_em) \
                 VALUES (?1, ?2, COALESCE(?3, CURRENT_TIMESTAMP))",
                    params![
                        obj.get("id").and_then(Value::as_i64),
                        versiculo_id,
                        obj.get("acessado_em").and_then(Value::as_str),
                    ],
                )?;
            }
        } // opcoes.historico

        // #120: capítulos lidos; ausente em exports antigos => mantém os atuais.
        if opcoes.capitulos_lidos
            && documento
                .get("capitulos_lidos")
                .is_some_and(|v| !v.is_null())
        {
            tx.execute("DELETE FROM capitulos_lidos", [])?;
            for (i, item) in lista(&documento, "capitulos_lidos")?.iter().enumerate() {
                let ctx = format!("capitulos_lidos[{i}]");
                let obj = item
                    .as_object()
                    .ok_or_else(|| BibliaError::Outro(format!("{ctx}: esperado um objeto")))?;
                let livro_id = campo_id(obj, "livro_id", &ctx)?;
                let capitulo = campo_id(obj, "capitulo", &ctx)?;
                let existe: i64 = tx.query_row(
                    "SELECT EXISTS(SELECT 1 FROM livros WHERE id = ?1)",
                    params![livro_id],
                    |r| r.get(0),
                )?;
                if existe == 0 {
                    return Err(BibliaError::Outro(format!(
                        "{ctx}: livro {livro_id} não existe"
                    )));
                }
                tx.execute(
                    "INSERT OR IGNORE INTO capitulos_lidos (livro_id, capitulo) VALUES (?1, ?2)",
                    params![livro_id, capitulo],
                )?;
            }
        }

        // Planos de leitura (#59): só substitui se a chave estiver presente
        // (retrocompat: exports v1 não têm `planos_leitura`).
        if opcoes.planos
            && documento
                .get("planos_leitura")
                .is_some_and(|v| !v.is_null())
        {
            tx.execute("DELETE FROM plano_progresso", [])?;
            tx.execute("DELETE FROM plano_itens", [])?;
            tx.execute("DELETE FROM planos_leitura", [])?;
            for (i, item) in lista(&documento, "planos_leitura")?.iter().enumerate() {
                let ctx = format!("planos_leitura[{i}]");
                let obj = item
                    .as_object()
                    .ok_or_else(|| BibliaError::Outro(format!("{ctx}: esperado um objeto")))?;
                let nome = campo_texto(obj, "nome", &ctx)?;
                let total_dias = obj.get("total_dias").and_then(Value::as_i64).unwrap_or(0);
                let embutido = obj
                    .get("embutido")
                    .and_then(Value::as_bool)
                    .unwrap_or(false);
                // #120: `pausado`/`pausado_em`/`repetir` retrocompatíveis
                // (ausentes em exports antigos => defaults do schema).
                let pausado = obj.get("pausado").and_then(Value::as_bool).unwrap_or(false);
                let repetir = obj.get("repetir").and_then(Value::as_bool).unwrap_or(false);
                tx.execute(
                    "INSERT OR REPLACE INTO planos_leitura \
                     (id, slug, nome, descricao, embutido, total_dias, inicio, criado_em, \
                      pausado, pausado_em, repetir) \
                     VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, COALESCE(?8, CURRENT_TIMESTAMP), ?9, ?10, ?11)",
                    params![
                        obj.get("id").and_then(Value::as_i64),
                        obj.get("slug").and_then(Value::as_str),
                        nome,
                        obj.get("descricao").and_then(Value::as_str),
                        embutido,
                        total_dias,
                        obj.get("inicio").and_then(Value::as_str),
                        obj.get("criado_em").and_then(Value::as_str),
                        pausado,
                        obj.get("pausado_em").and_then(Value::as_str),
                        repetir,
                    ],
                )?;
                let plano_id = tx.last_insert_rowid();

                if let Some(itens) = obj.get("itens").and_then(Value::as_array) {
                    let mut stmt = tx.prepare(
                        "INSERT OR IGNORE INTO plano_itens (plano_id, dia, livro_id, capitulo) \
                         VALUES (?1, ?2, ?3, ?4)",
                    )?;
                    for item in itens {
                        let Some(o) = item.as_object() else { continue };
                        let dia = o.get("dia").and_then(Value::as_i64).unwrap_or(0);
                        let livro_id = o.get("livro_id").and_then(Value::as_i64).unwrap_or(0);
                        let capitulo = o.get("capitulo").and_then(Value::as_i64).unwrap_or(0);
                        if dia < 1 || livro_id < 1 || capitulo < 1 {
                            continue;
                        }
                        let livro_ok: bool = tx.query_row(
                            "SELECT EXISTS(SELECT 1 FROM livros WHERE id = ?1)",
                            params![livro_id],
                            |r| r.get(0),
                        )?;
                        if !livro_ok {
                            continue;
                        }
                        stmt.execute(params![plano_id, dia, livro_id, capitulo])?;
                    }
                }
                if let Some(progresso) = obj.get("progresso").and_then(Value::as_array) {
                    let mut stmt = tx.prepare(
                        "INSERT OR IGNORE INTO plano_progresso \
                         (plano_id, dia, livro_id, capitulo, concluido_em) \
                         VALUES (?1, ?2, ?3, ?4, COALESCE(?5, CURRENT_TIMESTAMP))",
                    )?;
                    for p in progresso {
                        let Some(o) = p.as_object() else { continue };
                        let dia = o.get("dia").and_then(Value::as_i64).unwrap_or(0);
                        let livro_id = o.get("livro_id").and_then(Value::as_i64).unwrap_or(0);
                        let capitulo = o.get("capitulo").and_then(Value::as_i64).unwrap_or(0);
                        if dia < 1 || livro_id < 1 || capitulo < 1 {
                            continue;
                        }
                        stmt.execute(params![
                            plano_id,
                            dia,
                            livro_id,
                            capitulo,
                            o.get("concluido_em").and_then(Value::as_str),
                        ])?;
                    }
                }
            }
        }

        // #173: tempo de leitura; ausente em exports antigos => mantém o atual.
        if opcoes.tempo_leitura {
            if let Some(tempo) = documento.get("tempo_leitura").filter(|v| !v.is_null()) {
                tx.execute("DELETE FROM tempo_leitura_dia", [])?;
                match tempo {
                    Value::Object(mapa) => {
                        for (dia, segundos) in mapa {
                            let Some(segundos) = segundos.as_i64() else {
                                continue;
                            };
                            if segundos < 0 {
                                continue;
                            }
                            tx.execute(
                            "INSERT OR REPLACE INTO tempo_leitura_dia (dia, segundos) VALUES (?1, ?2)",
                            params![dia, segundos],
                        )?;
                        }
                    }
                    Value::Array(lista_tempo) => {
                        for item in lista_tempo {
                            let (Some(dia), Some(segundos)) = (
                                item.get("dia").and_then(Value::as_str),
                                item.get("segundos").and_then(Value::as_i64),
                            ) else {
                                continue;
                            };
                            if segundos < 0 {
                                continue;
                            }
                            tx.execute(
                            "INSERT OR REPLACE INTO tempo_leitura_dia (dia, segundos) VALUES (?1, ?2)",
                            params![dia, segundos],
                        )?;
                        }
                    }
                    _ => {
                        return Err(BibliaError::Outro(
                            "campo 'tempo_leitura' deve ser um objeto dia → segundos".into(),
                        ));
                    }
                }
            }
        }

        if opcoes.configuracoes {
            if let Some(config) = documento.get("configuracoes") {
                let config = config.as_object().ok_or_else(|| {
                    BibliaError::Outro("campo 'configuracoes' deve ser um objeto".into())
                })?;
                for (chave, valor) in config {
                    // #174: allowlist fechada — chave fora de `chaves_config`
                    // é ignorada com registro, nunca gravada no banco.
                    if !crate::data::models::chaves_config::permitida(chave) {
                        eprintln!("importar: chave de configuração desconhecida ignorada: {chave}");
                        continue;
                    }
                    let texto = match valor {
                        Value::String(s) => s.clone(),
                        Value::Bool(b) => b.to_string(),
                        Value::Number(n) => n.to_string(),
                        Value::Null => continue,
                        _ => {
                            return Err(BibliaError::Outro(format!(
                                "configuracoes.{chave}: valor escalar esperado"
                            )))
                        }
                    };
                    tx.execute(
                        "INSERT OR REPLACE INTO configuracoes (chave, valor) VALUES (?1, ?2)",
                        params![chave, texto],
                    )?;
                }
            }
        }

        tx.commit()?;
        self.ultimo_registrado.set(None);
        // Re-semeia planos embutidos se a importação os limpou (#59).
        semear_planos_embutidos(&self.conn)?;
        checkpoint_wal(&self.conn)?;
        Ok(())
    }
}
