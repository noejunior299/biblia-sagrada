//! Submódulo de `data::service` (planos), dividido do monolito.
//!
//! Acessa campos e helpers privados do módulo pai (`super`), garantido
//! pela hierarquia de módulos do Rust; nada de estado novo aqui.

use super::*;

impl SqliteBibliaService {
    /// Todos os planos (embutidos + customizados), ordem alfabética.
    pub fn planos(&self) -> Result<Vec<PlanoLeitura>> {
        let mut stmt = self.conn.prepare(
            "SELECT id, slug, nome, descricao, embutido, total_dias, inicio, criado_em \
             FROM planos_leitura ORDER BY embutido DESC, nome",
        )?;
        let linhas = stmt.query_map([], plano_leitura_de)?;
        Ok(linhas.collect::<std::result::Result<Vec<_>, _>>()?)
    }

    /// Um plano por id; `None` se não existe.
    pub fn plano(&self, plano_id: i64) -> Result<Option<PlanoLeitura>> {
        let mut stmt = self.conn.prepare(
            "SELECT id, slug, nome, descricao, embutido, total_dias, inicio, criado_em \
             FROM planos_leitura WHERE id = ?1",
        )?;
        let r = stmt
            .query_row(params![plano_id], plano_leitura_de)
            .optional()?;
        Ok(r)
    }

    /// Um plano por `slug` (ex.: `biblia-1-ano`); `None` se não existe.
    pub fn plano_por_slug(&self, slug: &str) -> Result<Option<PlanoLeitura>> {
        let mut stmt = self.conn.prepare(
            "SELECT id, slug, nome, descricao, embutido, total_dias, inicio, criado_em \
             FROM planos_leitura WHERE slug = ?1",
        )?;
        let r = stmt.query_row(params![slug], plano_leitura_de).optional()?;
        Ok(r)
    }

    /// Itens de um plano; `dia` filtra um dia (1-based) se `Some`.
    /// Cada item traz `concluido` do `plano_progresso`.
    ///
    /// #119: num plano com `repetir` ao concluir, o progresso pertence ao
    /// **ciclo atual**: só conta `plano_progresso` concluído a partir do
    /// início do ciclo (`inicio` + voltas completas de `total_dias`). Sem
    /// esse corte, ao ciclar para o dia 1 tudo reaparecia concluído e o
    /// percentual ficava travado em 100%.
    pub fn plano_itens(&self, plano_id: i64, dia: Option<i32>) -> Result<Vec<PlanoItem>> {
        let mut condicao_ciclo = String::new();
        // A ordem dos `?` segue a ordem de aparição no SQL: o sub-select do
        // `EXISTS` (ciclo) vem antes do `WHERE` (plano, dia opcional).
        let mut args: Vec<rusqlite::types::Value> = Vec::new();
        if let Some(data_ciclo) = self.inicio_ciclo_atual(plano_id)? {
            condicao_ciclo = " AND pp.concluido_em >= ?".to_string();
            args.push(rusqlite::types::Value::Text(data_ciclo));
        }
        let mut condicao = String::new();
        args.push(rusqlite::types::Value::Integer(plano_id));
        if let Some(dia) = dia {
            condicao = " AND pi.dia = ?".to_string();
            args.push(rusqlite::types::Value::Integer(dia as i64));
        }
        let sql = format!(
            "SELECT pi.plano_id, pi.dia, pi.livro_id, pi.capitulo, l.nome, l.abreviacao, \
             EXISTS(SELECT 1 FROM plano_progresso pp WHERE pp.plano_id = pi.plano_id \
                    AND pp.dia = pi.dia AND pp.livro_id = pi.livro_id \
                    AND pp.capitulo = pi.capitulo{condicao_ciclo}) \
             FROM plano_itens pi JOIN livros l ON l.id = pi.livro_id \
             WHERE pi.plano_id = ?{condicao} ORDER BY pi.dia, l.ordem, pi.capitulo"
        );
        let mut stmt = self.conn.prepare(&sql)?;
        let linhas = stmt.query_map(rusqlite::params_from_iter(args), plano_item_de)?;
        Ok(linhas.collect::<std::result::Result<Vec<_>, _>>()?)
    }

    /// Início (`YYYY-MM-DD`) do ciclo atual de um plano com `repetir` (#119).
    ///
    /// Derivado do calendário de [`Self::dia_atual`]: `decorridos / total_dias`
    /// voltas completas desde `inicio` (respeitando a pausa, que congela a
    /// referência). `None` quando o plano não repete, não foi iniciado ou
    /// não existe — sem corte por ciclo, todo o progresso conta.
    fn inicio_ciclo_atual(&self, plano_id: i64) -> Result<Option<String>> {
        let Some(plano) = self.plano(plano_id)? else {
            return Ok(None);
        };
        let Some(inicio) = plano.inicio.as_deref().and_then(parse_data) else {
            return Ok(None);
        };
        let (pausado, pausado_em, repetir) = self.estado_calendario_plano(plano_id)?;
        if !repetir {
            return Ok(None);
        }
        let total = plano.total_dias.max(1) as i64;
        let hoje = Local::now().date_naive();
        let referencia = if pausado {
            pausado_em.as_deref().and_then(parse_data).unwrap_or(hoje)
        } else {
            hoje
        };
        let decorridos = (referencia - inicio).num_days().max(0);
        let ciclo = decorridos / total;
        Ok(Some(
            (inicio + chrono::Duration::days(ciclo * total))
                .format("%Y-%m-%d")
                .to_string(),
        ))
    }

    /// Dia atual (1-based). Calendário desde `inicio`; `None`/não iniciado = 1.
    /// Limitado a `1..=total_dias`. `total_dias == 0` => 1.
    fn dia_atual(&self, plano: &PlanoLeitura) -> i32 {
        let total = plano.total_dias.max(1);
        let Some(inicio) = plano.inicio.as_deref() else {
            return 1;
        };
        let Some(data_inicio) = parse_data(inicio) else {
            return 1;
        };
        // #105: pausa congela o dia; `repetir` cicla ao passar do total.
        let (pausado, pausado_em, repetir) = match self.estado_calendario_plano(plano.id) {
            Ok(v) => v,
            Err(erro) => {
                eprintln!("Bíblia Sagrada: estado do plano indisponível: {erro}");
                (false, None, false)
            }
        };
        let hoje = Local::now().date_naive();
        let referencia = if pausado {
            pausado_em.as_deref().and_then(parse_data).unwrap_or(hoje)
        } else {
            hoje
        };
        let decorridos = (referencia - data_inicio).num_days().max(0);
        if repetir {
            ((decorridos % total as i64) + 1) as i32
        } else {
            (decorridos + 1).clamp(1, total as i64) as i32
        }
    }

    /// `(pausado, pausado_em, repetir)` do plano (#105).
    pub(super) fn estado_calendario_plano(
        &self,
        plano_id: i64,
    ) -> Result<(bool, Option<String>, bool)> {
        self.conn
            .query_row(
                "SELECT pausado, pausado_em, repetir FROM planos_leitura WHERE id = ?1",
                params![plano_id],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
            )
            .map_err(Into::into)
    }

    /// Leitura de um dia específico (1-based). `None` se o plano não existe.
    pub fn plano_dia(&self, plano_id: i64, dia: i32) -> Result<Option<PlanoDia>> {
        let Some(plano) = self.plano(plano_id)? else {
            return Ok(None);
        };
        let itens = self.plano_itens(plano_id, Some(dia))?;
        Ok(Some(PlanoDia {
            plano_id,
            dia,
            total_dias: plano.total_dias,
            itens,
        }))
    }

    /// `plano_hoje` (issue #59): itens do dia atual do plano, com `concluido`.
    /// `None` se o plano não existe. Plano vazio => `itens` vazio.
    pub fn plano_hoje(&self, plano_id: i64) -> Result<Option<PlanoDia>> {
        let Some(plano) = self.plano(plano_id)? else {
            return Ok(None);
        };
        let dia = self.dia_atual(&plano);
        let itens = self.plano_itens(plano_id, Some(dia))?;
        Ok(Some(PlanoDia {
            plano_id,
            dia,
            total_dias: plano.total_dias,
            itens,
        }))
    }

    /// `progresso` (issue #59): %, dias concluídos, streak, etc.
    pub fn progresso(&self, plano_id: i64) -> Result<Progresso> {
        let plano = self.plano(plano_id)?;
        let total_dias = plano.as_ref().map(|p| p.total_dias).unwrap_or(0);
        let dia_atual = plano.as_ref().map(|p| self.dia_atual(p)).unwrap_or(1);
        let itens = self.plano_itens(plano_id, None)?;
        let total_itens = itens.len() as i64;
        let itens_concluidos = itens.iter().filter(|i| i.concluido).count() as i64;
        let restante = total_itens - itens_concluidos;
        let percentual = if total_itens == 0 {
            0.0
        } else {
            itens_concluidos as f64 / total_itens as f64 * 100.0
        };

        // Dias com todos os itens concluídos.
        let mut por_dia: std::collections::BTreeMap<i32, (i64, i64)> =
            std::collections::BTreeMap::new();
        for item in &itens {
            let e = por_dia.entry(item.dia).or_insert((0, 0));
            e.0 += 1;
            if item.concluido {
                e.1 += 1;
            }
        }
        let dias_concluidos = por_dia.values().filter(|(tot, conc)| tot == conc).count() as i64;

        let streak = self.streak_plano(plano_id, dia_atual)?;
        Ok(Progresso {
            plano_id,
            dia_atual,
            total_dias,
            total_itens,
            itens_concluidos,
            restante,
            percentual,
            dias_concluidos,
            streak,
        })
    }

    /// Sequência de dias consecutivos **do plano** concluídos por inteiro,
    /// terminando no dia atual (ou no anterior, se o atual está incompleto).
    /// Não usa datas de calendário (#105).
    fn streak_plano(&self, plano_id: i64, dia_atual: i32) -> Result<i64> {
        let itens = self.plano_itens(plano_id, None)?;
        let mut por_dia: std::collections::BTreeMap<i32, (i64, i64)> =
            std::collections::BTreeMap::new();
        for item in &itens {
            let e = por_dia.entry(item.dia).or_insert((0, 0));
            e.0 += 1;
            if item.concluido {
                e.1 += 1;
            }
        }
        let completa = |dia: i32| {
            por_dia
                .get(&dia)
                .map(|(tot, conc)| tot == conc && *tot > 0)
                .unwrap_or(false)
        };
        let mut dia = if completa(dia_atual) {
            dia_atual
        } else {
            dia_atual - 1
        };
        let mut streak = 0i64;
        while dia >= 1 && completa(dia) {
            streak += 1;
            dia -= 1;
        }
        Ok(streak)
    }

    /// Inicia o plano hoje (`inicio = data de hoje`). Não apaga progresso.
    pub fn iniciar_plano(&self, plano_id: i64) -> Result<()> {
        self.conn.execute(
            "UPDATE planos_leitura SET inicio = ?1 WHERE id = ?2",
            params![hoje_iso(), plano_id],
        )?;
        Ok(())
    }

    /// `reiniciar` (issue #59): limpa todo o progresso e reinicia em hoje.
    pub fn reiniciar_plano(&self, plano_id: i64) -> Result<()> {
        let tx = self.conn.unchecked_transaction()?;
        tx.execute(
            "DELETE FROM plano_progresso WHERE plano_id = ?1",
            params![plano_id],
        )?;
        tx.execute(
            "UPDATE planos_leitura SET inicio = ?1 WHERE id = ?2",
            params![hoje_iso(), plano_id],
        )?;
        tx.commit()?;
        Ok(())
    }

    /// `true` se o plano está pausado (#105).
    pub fn plano_pausado(&self, plano_id: i64) -> Result<bool> {
        self.conn
            .query_row(
                "SELECT pausado FROM planos_leitura WHERE id = ?1",
                params![plano_id],
                |r| r.get(0),
            )
            .optional()?
            .ok_or_else(|| BibliaError::Outro(format!("plano {plano_id} não existe")))
    }

    /// `true` se o plano reinicia ao concluir (#105).
    pub fn plano_repetir(&self, plano_id: i64) -> Result<bool> {
        self.conn
            .query_row(
                "SELECT repetir FROM planos_leitura WHERE id = ?1",
                params![plano_id],
                |r| r.get(0),
            )
            .optional()?
            .ok_or_else(|| BibliaError::Outro(format!("plano {plano_id} não existe")))
    }

    /// Liga/desliga o reinício automático ao concluir (#105).
    pub fn set_plano_repetir(&self, plano_id: i64, repetir: bool) -> Result<()> {
        self.conn.execute(
            "UPDATE planos_leitura SET repetir = ?1 WHERE id = ?2",
            params![repetir, plano_id],
        )?;
        Ok(())
    }

    /// Pausa o plano: o dia atual congela até retomar (#105).
    pub fn pausar_plano(&self, plano_id: i64) -> Result<()> {
        self.conn.execute(
            "UPDATE planos_leitura SET pausado = 1, pausado_em = ?1              WHERE id = ?2 AND pausado = 0",
            params![hoje_iso(), plano_id],
        )?;
        Ok(())
    }

    /// Retoma o plano deslocando `inicio` pelos dias pausados (#105).
    pub fn retomar_plano(&self, plano_id: i64) -> Result<()> {
        let linha: Option<(Option<String>, Option<String>)> = self
            .conn
            .query_row(
                "SELECT inicio, pausado_em FROM planos_leitura WHERE id = ?1",
                params![plano_id],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .optional()?;
        let Some((inicio, pausado_em)) = linha else {
            return Err(BibliaError::Outro(format!("plano {plano_id} não existe")));
        };
        match (
            inicio.as_deref().and_then(parse_data),
            pausado_em.as_deref().and_then(parse_data),
        ) {
            (Some(inicio), Some(pausado_em)) => {
                let dias = (Local::now().date_naive() - pausado_em).num_days().max(0);
                let novo = inicio + chrono::Duration::days(dias);
                self.conn.execute(
                    "UPDATE planos_leitura SET inicio = ?1, pausado = 0, pausado_em = NULL                      WHERE id = ?2",
                    params![novo.format("%Y-%m-%d").to_string(), plano_id],
                )?;
            }
            _ => {
                self.conn.execute(
                    "UPDATE planos_leitura SET pausado = 0, pausado_em = NULL WHERE id = ?1",
                    params![plano_id],
                )?;
            }
        }
        Ok(())
    }

    /// Mescla os itens de `origem` no fim de `destino` (custom), #105.
    ///
    /// `origem` permanece intacta. Retorna quantos itens foram adicionados.
    pub fn mesclar_planos(&self, destino: i64, origem: i64) -> Result<usize> {
        if destino == origem {
            return Err(BibliaError::Outro(
                "não é possível mesclar um plano com ele mesmo".into(),
            ));
        }
        let d = self
            .plano(destino)?
            .ok_or_else(|| BibliaError::Outro(format!("plano {destino} não existe")))?;
        if d.embutido {
            return Err(BibliaError::Outro(
                "planos embutidos não podem ser editados".into(),
            ));
        }
        if self.plano(origem)?.is_none() {
            return Err(BibliaError::Outro(format!("plano {origem} não existe")));
        }
        let offset = d.total_dias;
        let tx = self.conn.unchecked_transaction()?;
        let adicionados = tx.execute(
            "INSERT OR IGNORE INTO plano_itens (plano_id, dia, livro_id, capitulo)              SELECT ?1, dia + ?2, livro_id, capitulo FROM plano_itens WHERE plano_id = ?3",
            params![destino, offset, origem],
        )?;
        tx.execute(
            "UPDATE planos_leitura SET total_dias =              (SELECT COALESCE(MAX(dia), 0) FROM plano_itens WHERE plano_id = ?1) WHERE id = ?1",
            params![destino],
        )?;
        tx.commit()?;
        Ok(adicionados)
    }

    /// Cria um plano customizado (vazio, `total_dias = 0`, `embutido = false`).
    /// Retorna o `id`. Itens são adicionados com [`Self::adicionar_plano_item`].
    pub fn criar_plano(&self, nome: &str, descricao: Option<&str>) -> Result<i64> {
        let nome = nome.trim();
        if nome.is_empty() {
            return Err(BibliaError::Outro(
                "nome do plano não pode ser vazio".into(),
            ));
        }
        self.conn.execute(
            "INSERT INTO planos_leitura (slug, nome, descricao, embutido, total_dias, inicio) \
             VALUES (NULL, ?1, ?2, 0, 0, ?3)",
            params![nome, descricao, hoje_iso()],
        )?;
        Ok(self.conn.last_insert_rowid())
    }

    /// Adiciona um item (capítulo) a um dia. Valida plano e capítulo existente.
    /// `total_dias` é recalculado. Item duplicado é ignorado.
    pub fn adicionar_plano_item(
        &self,
        plano_id: i64,
        dia: i32,
        livro_id: i64,
        capitulo: i32,
    ) -> Result<()> {
        if dia < 1 {
            return Err(BibliaError::Outro("dia deve ser >= 1".into()));
        }
        if self.plano(plano_id)?.is_none() {
            return Err(BibliaError::Outro(format!("plano {plano_id} não existe")));
        }
        let capitulo_ok: bool = self.conn.query_row(
            "SELECT EXISTS(SELECT 1 FROM capitulos WHERE livro_id = ?1 AND numero = ?2)",
            params![livro_id, capitulo],
            |r| r.get(0),
        )?;
        if !capitulo_ok {
            return Err(BibliaError::Outro(format!(
                "capítulo não existe: livro {livro_id}, capítulo {capitulo}"
            )));
        }
        let tx = self.conn.unchecked_transaction()?;
        tx.execute(
            "INSERT OR IGNORE INTO plano_itens (plano_id, dia, livro_id, capitulo) \
             VALUES (?1, ?2, ?3, ?4)",
            params![plano_id, dia, livro_id, capitulo],
        )?;
        tx.execute(
            "UPDATE planos_leitura SET total_dias = \
             (SELECT COALESCE(MAX(dia), 0) FROM plano_itens WHERE plano_id = ?1) WHERE id = ?1",
            params![plano_id],
        )?;
        tx.commit()?;
        Ok(())
    }

    /// Remove um item; `total_dias` é recalculado. Remove progresso do item.
    pub fn remover_plano_item(
        &self,
        plano_id: i64,
        dia: i32,
        livro_id: i64,
        capitulo: i32,
    ) -> Result<()> {
        let tx = self.conn.unchecked_transaction()?;
        tx.execute(
            "DELETE FROM plano_itens WHERE plano_id = ?1 AND dia = ?2 AND livro_id = ?3 AND capitulo = ?4",
            params![plano_id, dia, livro_id, capitulo],
        )?;
        tx.execute(
            "DELETE FROM plano_progresso WHERE plano_id = ?1 AND dia = ?2 AND livro_id = ?3 AND capitulo = ?4",
            params![plano_id, dia, livro_id, capitulo],
        )?;
        tx.execute(
            "UPDATE planos_leitura SET total_dias = \
             (SELECT COALESCE(MAX(dia), 0) FROM plano_itens WHERE plano_id = ?1) WHERE id = ?1",
            params![plano_id],
        )?;
        tx.commit()?;
        Ok(())
    }

    /// Remove um plano customizado e seus itens/progresso.
    /// Planos embutidos (`embutido = 1`) não podem ser removidos.
    pub fn remover_plano(&self, plano_id: i64) -> Result<()> {
        let embutido: Option<bool> = self
            .conn
            .query_row(
                "SELECT embutido FROM planos_leitura WHERE id = ?1",
                params![plano_id],
                |r| r.get(0),
            )
            .optional()?;
        match embutido {
            None => return Err(BibliaError::Outro(format!("plano {plano_id} não existe"))),
            Some(true) => {
                return Err(BibliaError::Outro(
                    "planos embutidos não podem ser removidos".into(),
                ))
            }
            Some(false) => {}
        }
        let tx = self.conn.unchecked_transaction()?;
        // `ON DELETE CASCADE` cobre itens/progresso; explícito por segurança.
        tx.execute(
            "DELETE FROM plano_progresso WHERE plano_id = ?1",
            params![plano_id],
        )?;
        tx.execute(
            "DELETE FROM plano_itens WHERE plano_id = ?1",
            params![plano_id],
        )?;
        tx.execute(
            "DELETE FROM planos_leitura WHERE id = ?1",
            params![plano_id],
        )?;
        tx.commit()?;
        Ok(())
    }

    /// Renomeia um plano custom (#94). Embutidos são somente leitura.
    pub fn renomear_plano(&self, plano_id: i64, nome: &str) -> Result<()> {
        let nome = nome.trim();
        if nome.is_empty() {
            return Err(BibliaError::Outro(
                "nome do plano não pode ser vazio".into(),
            ));
        }
        let embutido: Option<bool> = self
            .conn
            .query_row(
                "SELECT embutido FROM planos_leitura WHERE id = ?1",
                params![plano_id],
                |r| r.get(0),
            )
            .optional()?;
        match embutido {
            None => return Err(BibliaError::Outro(format!("plano {plano_id} não existe"))),
            Some(true) => {
                return Err(BibliaError::Outro(
                    "planos embutidos não podem ser renomeados".into(),
                ))
            }
            Some(false) => {}
        }
        self.conn.execute(
            "UPDATE planos_leitura SET nome = ?1 WHERE id = ?2",
            params![nome, plano_id],
        )?;
        Ok(())
    }

    /// Conteúdo `.ics` (RFC 5545) do plano: um VEVENT por dia (#95).
    ///
    /// Datas partem de `inicio` (ou hoje) e cada dia é um evento de dia inteiro
    /// com os capítulos na descrição.
    pub fn plano_ics(&self, plano_id: i64) -> Result<String> {
        let plano = self
            .plano(plano_id)?
            .ok_or_else(|| BibliaError::Outro(format!("plano {plano_id} não existe")))?;
        let inicio = plano
            .inicio
            .as_deref()
            .and_then(parse_data)
            .unwrap_or_else(|| Local::now().date_naive());
        let itens = self.plano_itens(plano_id, None)?;
        let mut por_dia: std::collections::BTreeMap<i32, Vec<String>> =
            std::collections::BTreeMap::new();
        for item in &itens {
            por_dia
                .entry(item.dia)
                .or_default()
                .push(format!("{} {}", item.abreviacao, item.capitulo));
        }

        let agora = Local::now().format("%Y%m%dT%H%M%S").to_string();
        let mut linhas: Vec<String> = vec![
            "BEGIN:VCALENDAR".to_string(),
            "VERSION:2.0".to_string(),
            "PRODID:-//Biblia Sagrada//Plano de leitura//PT-BR".to_string(),
            "CALSCALE:GREGORIAN".to_string(),
        ];
        for (dia, capitulos) in por_dia {
            let data = inicio + chrono::Duration::days((dia - 1) as i64);
            linhas.push("BEGIN:VEVENT".to_string());
            linhas.push(format!("UID:biblia-sagrada-plano-{plano_id}-{dia}@local"));
            linhas.push(format!("DTSTAMP:{agora}"));
            linhas.push(format!("DTSTART;VALUE=DATE:{}", data.format("%Y%m%d")));
            linhas.push(format!(
                "SUMMARY:{}",
                crate::data::ics::escapar_ics(&format!("{} — dia {dia}", plano.nome))
            ));
            linhas.push(format!(
                "DESCRIPTION:{}",
                crate::data::ics::escapar_ics(&capitulos.join(", "))
            ));
            linhas.push("END:VEVENT".to_string());
        }
        linhas.push("END:VCALENDAR".to_string());
        // #139: RFC 5545 — nenhuma linha lógica passa de 75 octetos; as
        // continuações são dobradas com CRLF + um espaço inicial.
        let mut saida = String::new();
        for linha in &linhas {
            saida.push_str(&crate::data::ics::dobrar_linha_ics(linha));
            saida.push_str("\r\n");
        }
        Ok(saida)
    }
}
