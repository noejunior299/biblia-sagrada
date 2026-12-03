//! Serviço canônico SQLite (`SqliteBibliaService`).
//!
//! - Schema e PRAGMAs conforme `docs/rust-migration-spec.md`.
//! - FTS5 externo (`content='versiculos'`) com triggers de insert/update/delete.
//!   O comando `rebuild` do FTS5 não funciona com este schema (as colunas
//!   `livro_nome`/`capitulo`/`numero` não existem em `versiculos`), por isso a
//!   reindexação é feita com um `INSERT ... SELECT` pelos mesmos valores dos
//!   triggers. Na importação inicial os triggers são removidos, o KJA entra em
//!   uma única transação e o índice é populado uma vez depois do commit.
//! - Se o SQLite foi compilado sem FTS5, a busca cai para `LIKE` automaticamente.
//! - A importação do KJA.json só acontece quando `COUNT(versiculos) = 0`,
//!   preservando favoritos, anotações e histórico do usuário.
//! - `synchronous=NORMAL` é mantido; ao final da importação/reindexação é
//!   executado `PRAGMA wal_checkpoint(TRUNCATE)` para não deixar um `-wal` grande.

use std::cell::Cell;
use std::collections::HashMap;
use std::path::{Path, PathBuf};

use chrono::{Datelike, Local};
use rusqlite::{params, Connection, OptionalExtension};
use serde_json::{json, Value};

/// Reexportado para quem usa `crate::data::service::EstadoImportacao`.
pub use crate::data::models::EstadoImportacao;
use crate::data::models::{
    Anotacao, BibliaError, Configuracoes, EscopoBusca, Estatisticas, FamiliaFonte, Favorito,
    Historico, HistoricoVersiculo, Livro, Paginacao, Result, ResultadoBusca, ResultadoPagina,
    TamanhoFonte, Tema, Testamento, Versiculo, VERSAO_EXPORTACAO,
};
use crate::data::seed::{self, CapituloSeed, VersiculoSeed};
use crate::util::normalizar;

const SCHEMA_SQL: &str = r#"
CREATE TABLE IF NOT EXISTS livros (
    id INTEGER PRIMARY KEY,
    nome TEXT NOT NULL,
    abreviacao TEXT NOT NULL,
    testamento TEXT NOT NULL CHECK(testamento IN ('Antigo','Novo')),
    ordem INTEGER NOT NULL,
    capitulos_total INTEGER NOT NULL
);
CREATE TABLE IF NOT EXISTS capitulos (
    id INTEGER PRIMARY KEY,
    livro_id INTEGER NOT NULL REFERENCES livros(id),
    numero INTEGER NOT NULL,
    versiculos_total INTEGER NOT NULL,
    UNIQUE(livro_id, numero)
);
CREATE TABLE IF NOT EXISTS versiculos (
    id INTEGER PRIMARY KEY,
    livro_id INTEGER NOT NULL REFERENCES livros(id),
    capitulo INTEGER NOT NULL,
    numero INTEGER NOT NULL,
    texto TEXT NOT NULL,
    UNIQUE(livro_id, capitulo, numero)
);
CREATE TABLE IF NOT EXISTS favoritos (
    id INTEGER PRIMARY KEY,
    versiculo_id INTEGER NOT NULL UNIQUE REFERENCES versiculos(id),
    criado_em DATETIME DEFAULT CURRENT_TIMESTAMP
);
CREATE TABLE IF NOT EXISTS anotacoes (
    id INTEGER PRIMARY KEY,
    versiculo_id INTEGER NOT NULL REFERENCES versiculos(id),
    titulo TEXT NOT NULL,
    conteudo TEXT NOT NULL,
    criado_em DATETIME DEFAULT CURRENT_TIMESTAMP,
    atualizado_em DATETIME DEFAULT CURRENT_TIMESTAMP
);
CREATE TABLE IF NOT EXISTS historico_leitura (
    id INTEGER PRIMARY KEY,
    livro_id INTEGER NOT NULL REFERENCES livros(id),
    capitulo INTEGER NOT NULL,
    acessado_em DATETIME DEFAULT CURRENT_TIMESTAMP
);
CREATE TABLE IF NOT EXISTS historico_versiculos (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    versiculo_id INTEGER NOT NULL,
    acessado_em DATETIME DEFAULT CURRENT_TIMESTAMP,
    FOREIGN KEY (versiculo_id) REFERENCES versiculos(id)
);
CREATE TABLE IF NOT EXISTS configuracoes (
    chave TEXT PRIMARY KEY,
    valor TEXT NOT NULL
);
CREATE INDEX IF NOT EXISTS idx_versiculos_livro_capitulo ON versiculos(livro_id, capitulo);
CREATE INDEX IF NOT EXISTS idx_favoritos_versiculo ON favoritos(versiculo_id);
CREATE INDEX IF NOT EXISTS idx_anotacoes_versiculo ON anotacoes(versiculo_id);
CREATE INDEX IF NOT EXISTS idx_historico_livro ON historico_leitura(livro_id);
CREATE INDEX IF NOT EXISTS idx_historico_versiculos_versiculo ON historico_versiculos(versiculo_id);
"#;

const FTS_TABELA_SQL: &str = r#"
CREATE VIRTUAL TABLE IF NOT EXISTS versiculos_fts USING fts5(
    livro_nome, capitulo, numero, texto,
    content='versiculos', content_rowid='id',
    tokenize='unicode61 remove_diacritics 2'
);
"#;

const FTS_TRIGGERS_SQL: &str = r#"
CREATE TRIGGER IF NOT EXISTS versiculos_ai AFTER INSERT ON versiculos BEGIN
    INSERT INTO versiculos_fts(rowid, livro_nome, capitulo, numero, texto)
    SELECT new.id, l.nome, new.capitulo, new.numero, new.texto
    FROM livros l WHERE l.id = new.livro_id;
END;
CREATE TRIGGER IF NOT EXISTS versiculos_ad AFTER DELETE ON versiculos BEGIN
    INSERT INTO versiculos_fts(versiculos_fts, rowid, livro_nome, capitulo, numero, texto)
    VALUES('delete', old.id,
        (SELECT nome FROM livros WHERE id = old.livro_id),
        old.capitulo, old.numero, old.texto);
END;
CREATE TRIGGER IF NOT EXISTS versiculos_au AFTER UPDATE ON versiculos BEGIN
    INSERT INTO versiculos_fts(versiculos_fts, rowid, livro_nome, capitulo, numero, texto)
    VALUES('delete', old.id,
        (SELECT nome FROM livros WHERE id = old.livro_id),
        old.capitulo, old.numero, old.texto);
    INSERT INTO versiculos_fts(rowid, livro_nome, capitulo, numero, texto)
    SELECT new.id, l.nome, new.capitulo, new.numero, new.texto
    FROM livros l WHERE l.id = new.livro_id;
END;
"#;

/// Remove só os triggers: a tabela FTS é preservada e reindexada em massa.
const DROPAR_TRIGGERS_FTS_SQL: &str = r#"
DROP TRIGGER IF EXISTS versiculos_ai;
DROP TRIGGER IF EXISTS versiculos_ad;
DROP TRIGGER IF EXISTS versiculos_au;
"#;

/// Descarta uma tabela FTS incompatível (ou sem FTS5) junto com seus triggers.
const DROPAR_FTS_SQL: &str = r#"
DROP TRIGGER IF EXISTS versiculos_ai;
DROP TRIGGER IF EXISTS versiculos_ad;
DROP TRIGGER IF EXISTS versiculos_au;
DROP TABLE IF EXISTS versiculos_fts;
"#;

const COLUNAS_BUSCA: &str = "v.id AS versiculo_id, l.nome AS livro_nome, \
     l.abreviacao AS abreviacao, v.capitulo, v.numero AS versiculo_numero, \
     v.texto, l.testamento";

const CONFIG_PADRAO: &[(&str, &str)] = &[
    ("tema", "claro"),
    ("tamanho_fonte", "media"),
    ("familia_fonte", "serif"),
    ("mostrar_numeros", "true"),
    ("versao_biblia", "King James em Português"),
    ("backup_automatico", "true"),
    ("notificacao_versiculo_dia", "true"),
    ("formato_exportacao", "json"),
    ("reduce_motion", "false"),
    ("escala_global", "1.0"),
];

/// Aliases aceitos pelo parser de referência. O alvo é sempre uma abreviação
/// canônica do KJA (já normalizada: minúsculas sem acento).
const ALIASES_REFERENCIA: &[(&str, &str)] = &[
    ("genesis", "gn"),
    ("genese", "gn"),
    ("exodo", "ex"),
    ("salmos", "sl"),
    ("salmo", "sl"),
    ("provverbios", "pv"), // grafia comum erroneamente duplicada
    ("proverbios", "pv"),
    ("mateus", "mt"),
    ("joao", "jo"),
    ("1 joao", "1jo"),
    ("2 joao", "2jo"),
    ("3 joao", "3jo"),
    ("1 jo", "1jo"),
    ("2 jo", "2jo"),
    ("3 jo", "3jo"),
    ("apocalipse", "ap"),
    ("marcos", "mc"),
    ("lucas", "lc"),
    ("atos", "at"),
    ("romanos", "rm"),
    ("1 corintios", "1co"),
    ("2 corintios", "2co"),
    ("galatas", "gl"),
    ("efesios", "ef"),
    ("filipenses", "fp"),
    ("colossenses", "cl"),
    ("hebreus", "hb"),
    ("tiago", "tg"),
    ("judas", "jd"),
];

/// Palavras que indicam capítulo/versículo e não devem ser lidas como números.
const PALAVRAS_REFERENCIA: &[&str] = &[
    "capitulo",
    "caps",
    "cap",
    "versiculo",
    "vers",
    "ver",
    "v",
    "versos",
    "verso",
];

/// Cursor da importação diferida (#41): um livro por `passo_importacao`.
///
/// O seed é parseado uma única vez; os capítulos/versículos ficam agrupados
/// por livro para que cada passo insira apenas o livro corrente.
struct Importacao {
    /// 66 livros do seed, em ordem canônica.
    livros: Vec<Livro>,
    /// Capítulos agrupados pelo índice do livro em `livros`.
    capitulos: Vec<Vec<CapituloSeed>>,
    /// Versículos agrupados pelo índice do livro em `livros`.
    versiculos: Vec<Vec<VersiculoSeed>>,
    /// Próximo livro a importar (0..=66).
    proximo: usize,
    /// Triggers removidos na abertura: popular o FTS uma vez no último passo.
    fts_pendente: bool,
}

impl Importacao {
    fn do_seed() -> Result<Self> {
        let (livros, capitulos, versiculos) = seed::carregar_tudo()?;
        let total = livros.len();
        let mut por_livro_capitulos = vec![Vec::new(); total];
        let mut por_livro_versiculos = vec![Vec::new(); total];

        for capitulo in capitulos {
            let indice = (capitulo.livro_id - 1) as usize;
            por_livro_capitulos
                .get_mut(indice)
                .ok_or_else(|| {
                    BibliaError::Outro(format!(
                        "capítulo do livro {} fora do seed",
                        capitulo.livro_id
                    ))
                })?
                .push(capitulo);
        }
        for versiculo in versiculos {
            let indice = (versiculo.livro_id - 1) as usize;
            por_livro_versiculos
                .get_mut(indice)
                .ok_or_else(|| {
                    BibliaError::Outro(format!(
                        "versículo do livro {} fora do seed",
                        versiculo.livro_id
                    ))
                })?
                .push(versiculo);
        }

        Ok(Self {
            livros,
            capitulos: por_livro_capitulos,
            versiculos: por_livro_versiculos,
            proximo: 0,
            fts_pendente: false,
        })
    }

    fn total(&self) -> usize {
        self.livros.len()
    }
}

/// Serviço de dados com uma conexão SQLite própria.
pub struct SqliteBibliaService {
    conn: Connection,
    fts: bool,
    /// Último versículo registrado nesta sessão (issue #34). Evita o
    /// `DELETE`+`INSERT` duplicado quando o chamador registra o mesmo versículo
    /// duas vezes seguidas; um acesso a outro versículo libera a proteção.
    ultimo_registrado: Cell<Option<i64>>,
    /// Importação em curso (apenas em `abrir_com_progresso` com banco vazio).
    /// `None` quando o banco já estava pronto ou após o último passo.
    importacao: Option<Importacao>,
}

impl SqliteBibliaService {
    /// Abre (ou cria) `dirs::data_local_dir()/biblia-sagrada/biblia.db`.
    /// Com banco vazio, importa o KJA de uma vez (comportamento legado).
    pub fn open() -> Result<Self> {
        let caminho = caminho_padrao()?;
        Self::open_path(&caminho)
    }

    /// Abre o banco padrão **sem** importar os 31.102 versículos (#41).
    ///
    /// Schema, FTS, índices e configurações são criados normalmente. Num banco
    /// vazio devolve `EmAndamento { atual: 0, total: 66 }`: o chamador deve
    /// chamar `passo_importacao()` uma vez por frame até `Concluido`. Num banco
    /// já populado devolve `Concluido` e configura o FTS normalmente.
    pub fn abrir_com_progresso() -> Result<(Self, EstadoImportacao)> {
        let caminho = caminho_padrao()?;
        Self::abrir_path_com_progresso(&caminho)
    }

    /// Abre um banco em arquivo arbitrário (útil em testes e migrações).
    pub fn open_path(caminho: &Path) -> Result<Self> {
        Self::inicializar(Connection::open(caminho)?, true).map(|(servico, _)| servico)
    }

    /// Variante de [`Self::abrir_com_progresso`] com caminho explícito.
    pub fn abrir_path_com_progresso(caminho: &Path) -> Result<(Self, EstadoImportacao)> {
        Self::inicializar(Connection::open(caminho)?, false)
    }

    /// Banco em memória, com o mesmo schema/seed; usado pelos testes.
    pub fn open_in_memory() -> Result<Self> {
        Self::inicializar(Connection::open_in_memory()?, true).map(|(servico, _)| servico)
    }

    /// Inicialização comum a `open()` (carga síncrona) e `abrir_com_progresso()`
    /// (carga diferida, um livro por passo).
    fn inicializar(conn: Connection, importar_tudo: bool) -> Result<(Self, EstadoImportacao)> {
        conn.execute_batch(
            "PRAGMA journal_mode=WAL; PRAGMA synchronous=NORMAL; \
             PRAGMA busy_timeout=30000; PRAGMA foreign_keys=ON;",
        )?;
        // #60 `normalizar` consistente: mesma normalização (minúsculas sem
        // diacríticos, `crate::util::normalizar`) no SQL e no app.
        conn.create_scalar_function(
            "normalizar",
            1,
            rusqlite::functions::FunctionFlags::SQLITE_UTF8
                | rusqlite::functions::FunctionFlags::SQLITE_DETERMINISTIC,
            |ctx| {
                let s: String = ctx.get(0)?;
                Ok(normalizar(&s))
            },
        )?;
        conn.execute_batch(SCHEMA_SQL)?;
        inserir_configuracoes_padrao(&conn)?;

        let total: i64 = conn.query_row("SELECT COUNT(*) FROM versiculos", [], |r| r.get(0))?;
        let importar = total == 0;

        // Uma tabela FTS legada (contentless) ou com outra definição é descartada:
        // os triggers só funcionam com o schema externo canônico.
        let sql_fts: Option<String> = conn
            .query_row(
                "SELECT sql FROM sqlite_master WHERE type='table' AND name='versiculos_fts'",
                [],
                |r| r.get(0),
            )
            .optional()?;
        let fts_compativel = sql_fts
            .as_deref()
            .map(|sql| sql.contains("content='versiculos'") && sql.contains("remove_diacritics 2"))
            .unwrap_or(false);
        let mut fts = true;
        if sql_fts.is_some() && !fts_compativel && conn.execute_batch(DROPAR_FTS_SQL).is_err() {
            fts = false;
        }
        if fts
            && (conn.execute_batch(FTS_TABELA_SQL).is_err()
                || conn.execute_batch(FTS_TRIGGERS_SQL).is_err())
        {
            // SQLite sem FTS5: a busca usa o fallback LIKE.
            fts = false;
        }

        #[cfg(debug_assertions)]
        let cronometro = std::time::Instant::now();
        let mut fts_pendente = false;

        if importar && importar_tudo {
            // Sem triggers durante a carga: 31.102 inserções não pagam, cada
            // uma, por uma consulta auxiliar no FTS. O índice é populado uma
            // única vez, depois do commit.
            if fts && conn.execute_batch(DROPAR_TRIGGERS_FTS_SQL).is_err() {
                fts = false;
            }
            importar_kja(&conn)?;
            if fts {
                popular_fts(&conn)?;
                conn.execute_batch(FTS_TRIGGERS_SQL)?;
            }
            #[cfg(debug_assertions)]
            eprintln!(
                "[biblia-sagrada] importação em lote do KJA concluída em {:?}",
                cronometro.elapsed()
            );
        } else if importar {
            // Importação diferida: os triggers voltam no último passo, junto
            // com a reindexação única do FTS.
            if fts && conn.execute_batch(DROPAR_TRIGGERS_FTS_SQL).is_err() {
                fts = false;
            }
            fts_pendente = fts;
        } else if fts {
            // Banco migrado de versão antiga: reindexa só se o índice estiver
            // vazio (a presença de "Deus" serve de sentinela).
            let indexado: i64 = conn
                .query_row(
                    "SELECT EXISTS(SELECT 1 FROM versiculos_fts WHERE versiculos_fts MATCH 'Deus')",
                    [],
                    |r| r.get(0),
                )
                .unwrap_or(0);
            if indexado == 0 {
                popular_fts(&conn)?;
            }
            // Uma importação diferida interrompida pode ter deixado os
            // triggers removidos; `IF NOT EXISTS` torna isto inofensivo.
            conn.execute_batch(FTS_TRIGGERS_SQL)?;
        }

        let versao: i32 = conn.query_row("PRAGMA user_version", [], |r| r.get(0))?;
        if versao < 1 {
            conn.execute_batch("PRAGMA user_version = 1;")?;
        }

        // #43: após a importação/reindexação, devolve o `-wal` ao tamanho
        // mínimo. `synchronous=NORMAL` (acima) permanece inalterado.
        checkpoint_wal(&conn)?;

        let (importacao, estado) = if importar && !importar_tudo {
            let mut importacao = Importacao::do_seed()?;
            importacao.fts_pendente = fts_pendente;
            let estado = EstadoImportacao::EmAndamento {
                atual: 0,
                total: importacao.total(),
            };
            (Some(importacao), estado)
        } else {
            (None, EstadoImportacao::Concluido)
        };

        Ok((
            Self {
                conn,
                fts,
                ultimo_registrado: Cell::new(None),
                importacao,
            },
            estado,
        ))
    }

    /// Importa o próximo livro do seed (capítulos + versículos) e devolve o
    /// progresso. Chamado uma vez por frame pelo App (#41).
    ///
    /// No último livro o FTS é populado uma única vez, os triggers são
    /// restabelecidos e o WAL sofre `TRUNCATE`. Depois de concluído, chamadas
    /// adicionais são inofensivas e devolvem `Concluido`.
    pub fn passo_importacao(&mut self) -> Result<EstadoImportacao> {
        let Some(estado) = self.importacao.as_mut() else {
            return Ok(EstadoImportacao::Concluido);
        };
        let total = estado.total();
        let indice = estado.proximo;
        if indice >= total {
            return Ok(EstadoImportacao::Concluido);
        }

        let livro = &estado.livros[indice];
        let capitulos = &estado.capitulos[indice];
        let versiculos = &estado.versiculos[indice];
        {
            let tx = self.conn.unchecked_transaction()?;
            tx.execute(
                "INSERT INTO livros (id, nome, abreviacao, testamento, ordem, capitulos_total) \
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
                params![
                    livro.id,
                    livro.nome.as_str(),
                    livro.abreviacao.as_str(),
                    livro.testamento.as_str(),
                    livro.ordem,
                    livro.capitulos_total
                ],
            )?;
            {
                let mut stmt = tx.prepare(
                    "INSERT INTO capitulos (livro_id, numero, versiculos_total) \
                     VALUES (?1, ?2, ?3)",
                )?;
                for capitulo in capitulos {
                    stmt.execute(params![
                        capitulo.livro_id,
                        capitulo.numero,
                        capitulo.versiculos_total
                    ])?;
                }
            }
            {
                let mut stmt = tx.prepare(
                    "INSERT INTO versiculos (id, livro_id, capitulo, numero, texto) \
                     VALUES (?1, ?2, ?3, ?4, ?5)",
                )?;
                inserir_versiculos(&mut stmt, versiculos)?;
            }
            tx.commit()?;
        }

        estado.proximo += 1;
        let atual = estado.proximo;
        let fts_pendente = estado.fts_pendente;
        if atual < total {
            return Ok(EstadoImportacao::EmAndamento { atual, total });
        }

        // Último livro: uma única reindexação e restabelecimento dos triggers.
        if fts_pendente && self.fts {
            popular_fts(&self.conn)?;
            if self.conn.execute_batch(FTS_TRIGGERS_SQL).is_err() {
                self.fts = false;
            }
        }
        checkpoint_wal(&self.conn)?;
        self.importacao = None;
        Ok(EstadoImportacao::Concluido)
    }

    pub fn livros(&self) -> Result<Vec<Livro>> {
        let mut stmt = self.conn.prepare(
            "SELECT id, nome, abreviacao, testamento, ordem, capitulos_total \
             FROM livros ORDER BY ordem",
        )?;
        let linhas = stmt.query_map([], |r| {
            Ok(Livro {
                id: r.get(0)?,
                nome: r.get(1)?,
                abreviacao: r.get(2)?,
                testamento: parse_testamento(&r.get::<_, String>(3)?),
                ordem: r.get(4)?,
                capitulos_total: r.get(5)?,
            })
        })?;
        Ok(linhas.collect::<std::result::Result<Vec<_>, _>>()?)
    }

    pub fn versiculos(&self, livro_id: i64, capitulo: i32) -> Result<Vec<Versiculo>> {
        let mut stmt = self.conn.prepare(
            "SELECT id, livro_id, capitulo, numero, texto FROM versiculos \
             WHERE livro_id = ?1 AND capitulo = ?2 ORDER BY numero",
        )?;
        let linhas = stmt.query_map(params![livro_id, capitulo], |r| Ok(versiculo_de(r, 0)))?;
        Ok(linhas.collect::<std::result::Result<Vec<_>, _>>()?)
    }

    /// Devolve o versículo e o nome do livro.
    pub fn versiculo(&self, id: i64) -> Result<Option<(Versiculo, String)>> {
        self.conn
            .query_row(
                "SELECT v.id, v.livro_id, v.capitulo, v.numero, v.texto, l.nome \
                 FROM versiculos v JOIN livros l ON v.livro_id = l.id WHERE v.id = ?1",
                params![id],
                |r| Ok((versiculo_de(r, 0), r.get(5)?)),
            )
            .optional()
            .map_err(Into::into)
    }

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

        let consulta = match consulta_fts(termo, exata) {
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
            exata,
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
        exata: bool,
        escopo: EscopoBusca,
        paginacao_sql: String,
        pagina: u32,
        limite: u32,
        offset: u32,
    ) -> Result<ResultadoPagina> {
        let partes: Vec<String> = if exata {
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
        let onde = format!(
            "WHERE normalizar(a.titulo) LIKE {padrao} ESCAPE '\\' \
             OR normalizar(a.conteudo) LIKE {padrao} ESCAPE '\\' \
             OR normalizar(v.texto) LIKE {padrao} ESCAPE '\\' \
             OR normalizar(l.nome) LIKE {padrao} ESCAPE '\\'"
        );
        let casam = format!(
            "FROM anotacoes a \
             JOIN versiculos v ON a.versiculo_id = v.id \
             JOIN livros l ON v.livro_id = l.id {onde}"
        );
        // total = versículos distintos que casam.
        let total: i64 = self.conn.query_row(
            &format!("SELECT COUNT(DISTINCT a.versiculo_id) {casam}"),
            [],
            |r| r.get(0),
        )?;
        let paginacao_sql = paginacao_sql(limite, offset);
        let from = format!(
            "FROM versiculos v JOIN livros l ON v.livro_id = l.id \
             WHERE v.id IN (SELECT a.versiculo_id {casam})"
        );
        let sql = format!(
            "SELECT {COLUNAS_BUSCA} {from} ORDER BY l.ordem, v.capitulo, v.numero{paginacao_sql}"
        );
        let itens = self.executar_busca(&sql, None)?;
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

    pub fn favoritos(&self) -> Result<Vec<Favorito>> {
        let mut stmt = self.conn.prepare(
            "SELECT f.id, f.versiculo_id, f.criado_em, l.nome, l.abreviacao, \
             v.capitulo, v.numero, v.texto, l.testamento \
             FROM favoritos f \
             JOIN versiculos v ON f.versiculo_id = v.id \
             JOIN livros l ON v.livro_id = l.id \
             ORDER BY f.criado_em DESC, f.id DESC",
        )?;
        let linhas = stmt.query_map([], |r| {
            Ok(Favorito {
                id: r.get(0)?,
                versiculo_id: r.get(1)?,
                criado_em: r.get(2)?,
                livro_nome: r.get(3)?,
                abreviacao: r.get(4)?,
                capitulo: r.get(5)?,
                versiculo_numero: r.get(6)?,
                texto: r.get(7)?,
                testamento: parse_testamento(&r.get::<_, String>(8)?),
            })
        })?;
        Ok(linhas.collect::<std::result::Result<Vec<_>, _>>()?)
    }

    pub fn is_favorito(&self, versiculo_id: i64) -> Result<bool> {
        let existe: i64 = self.conn.query_row(
            "SELECT EXISTS(SELECT 1 FROM favoritos WHERE versiculo_id = ?1)",
            params![versiculo_id],
            |r| r.get(0),
        )?;
        Ok(existe != 0)
    }

    /// `true` quando o versículo passou a ser favorito.
    pub fn toggle_favorito(&self, versiculo_id: i64) -> Result<bool> {
        if self.is_favorito(versiculo_id)? {
            self.conn.execute(
                "DELETE FROM favoritos WHERE versiculo_id = ?1",
                params![versiculo_id],
            )?;
            Ok(false)
        } else {
            self.conn.execute(
                "INSERT OR IGNORE INTO favoritos (versiculo_id) VALUES (?1)",
                params![versiculo_id],
            )?;
            Ok(true)
        }
    }

    pub fn anotacoes(&self) -> Result<Vec<Anotacao>> {
        let mut stmt = self.conn.prepare(
            "SELECT a.id, a.versiculo_id, a.titulo, a.conteudo, a.criado_em, a.atualizado_em, \
             l.nome, l.abreviacao, v.capitulo, v.numero, v.texto \
             FROM anotacoes a \
             JOIN versiculos v ON a.versiculo_id = v.id \
             JOIN livros l ON v.livro_id = l.id \
             ORDER BY a.atualizado_em DESC, a.id DESC",
        )?;
        let linhas = stmt.query_map([], |r| Ok(anotacao_de(r, 0)))?;
        Ok(linhas.collect::<std::result::Result<Vec<_>, _>>()?)
    }

    pub fn anotacoes_versiculo(&self, versiculo_id: i64) -> Result<Vec<Anotacao>> {
        let mut stmt = self.conn.prepare(
            "SELECT a.id, a.versiculo_id, a.titulo, a.conteudo, a.criado_em, a.atualizado_em, \
             l.nome, l.abreviacao, v.capitulo, v.numero, v.texto \
             FROM anotacoes a \
             JOIN versiculos v ON a.versiculo_id = v.id \
             JOIN livros l ON v.livro_id = l.id \
             WHERE a.versiculo_id = ?1 \
             ORDER BY a.criado_em DESC, a.id DESC",
        )?;
        let linhas = stmt.query_map(params![versiculo_id], |r| Ok(anotacao_de(r, 0)))?;
        Ok(linhas.collect::<std::result::Result<Vec<_>, _>>()?)
    }

    pub fn salvar_anotacao(&self, versiculo_id: i64, titulo: &str, conteudo: &str) -> Result<()> {
        self.conn.execute(
            "INSERT INTO anotacoes (versiculo_id, titulo, conteudo) VALUES (?1, ?2, ?3)",
            params![versiculo_id, titulo, conteudo],
        )?;
        Ok(())
    }

    pub fn atualizar_anotacao(&self, id: i64, titulo: &str, conteudo: &str) -> Result<()> {
        self.conn.execute(
            "UPDATE anotacoes SET titulo = ?1, conteudo = ?2, atualizado_em = CURRENT_TIMESTAMP \
             WHERE id = ?3",
            params![titulo, conteudo, id],
        )?;
        Ok(())
    }

    pub fn remover_anotacao(&self, id: i64) -> Result<()> {
        self.conn
            .execute("DELETE FROM anotacoes WHERE id = ?1", params![id])?;
        Ok(())
    }

    /// Dedupe por livro/capítulo e poda o histórico a 50 linhas.
    pub fn registrar_historico(&self, livro_id: i64, capitulo: i32) -> Result<()> {
        let tx = self.conn.unchecked_transaction()?;
        tx.execute(
            "DELETE FROM historico_leitura WHERE livro_id = ?1 AND capitulo = ?2",
            params![livro_id, capitulo],
        )?;
        tx.execute(
            "INSERT INTO historico_leitura (livro_id, capitulo) VALUES (?1, ?2)",
            params![livro_id, capitulo],
        )?;
        tx.execute(
            "DELETE FROM historico_leitura WHERE id NOT IN \
             (SELECT id FROM historico_leitura ORDER BY acessado_em DESC, id DESC LIMIT 50)",
            [],
        )?;
        tx.commit()?;
        Ok(())
    }

    /// Os 20 acessos mais recentes.
    pub fn historico(&self) -> Result<Vec<Historico>> {
        let mut stmt = self.conn.prepare(
            "SELECT h.id, h.livro_id, h.capitulo, h.acessado_em, l.nome, l.abreviacao \
             FROM historico_leitura h JOIN livros l ON h.livro_id = l.id \
             ORDER BY h.acessado_em DESC, h.id DESC LIMIT 20",
        )?;
        let linhas = stmt.query_map([], |r| {
            Ok(Historico {
                id: r.get(0)?,
                livro_id: r.get(1)?,
                capitulo: r.get(2)?,
                acessado_em: r.get(3)?,
                livro_nome: r.get(4)?,
                abreviacao: r.get(5)?,
            })
        })?;
        Ok(linhas.collect::<std::result::Result<Vec<_>, _>>()?)
    }

    /// Registra o acesso direto a um versículo, mantendo no máximo 50 entradas.
    /// Acessos repetidos ao mesmo versículo substituem o anterior (dedupe).
    ///
    /// Uma segunda chamada consecutiva com o mesmo id é ignorada: não cria
    /// linha nova nem reescreve `acessado_em` (#34). Se outro versículo foi
    /// registrado no meio, o reacesso volta a trazer o versículo ao topo.
    pub fn registrar_versiculo(&self, versiculo_id: i64) -> Result<()> {
        if self.ultimo_registrado.get() == Some(versiculo_id) {
            return Ok(());
        }
        let tx = self.conn.unchecked_transaction()?;
        tx.execute(
            "DELETE FROM historico_versiculos WHERE versiculo_id = ?1",
            params![versiculo_id],
        )?;
        tx.execute(
            "INSERT INTO historico_versiculos (versiculo_id) VALUES (?1)",
            params![versiculo_id],
        )?;
        tx.execute(
            "DELETE FROM historico_versiculos WHERE id NOT IN \
             (SELECT id FROM historico_versiculos ORDER BY acessado_em DESC, id DESC LIMIT 50)",
            [],
        )?;
        tx.commit()?;
        self.ultimo_registrado.set(Some(versiculo_id));
        Ok(())
    }

    /// Os 20 versículos acessados diretamente mais recentes.
    pub fn historico_versiculos(&self) -> Result<Vec<HistoricoVersiculo>> {
        let mut stmt = self.conn.prepare(
            "SELECT h.id, h.versiculo_id, h.acessado_em, l.nome, l.abreviacao, \
             v.capitulo, v.numero, v.texto \
             FROM historico_versiculos h \
             JOIN versiculos v ON h.versiculo_id = v.id \
             JOIN livros l ON v.livro_id = l.id \
             ORDER BY h.acessado_em DESC, h.id DESC LIMIT 20",
        )?;
        let linhas = stmt.query_map([], |r| {
            Ok(HistoricoVersiculo {
                id: r.get(0)?,
                versiculo_id: r.get(1)?,
                acessado_em: r.get(2)?,
                livro_nome: r.get(3)?,
                abreviacao: r.get(4)?,
                capitulo: r.get(5)?,
                numero: r.get(6)?,
                texto: r.get(7)?,
            })
        })?;
        Ok(linhas.collect::<std::result::Result<Vec<_>, _>>()?)
    }

    /// Remove um capítulo do histórico de leitura pelo id (#30).
    pub fn remover_historico(&self, id: i64) -> Result<()> {
        let tx = self.conn.unchecked_transaction()?;
        tx.execute("DELETE FROM historico_leitura WHERE id = ?1", params![id])?;
        tx.commit()?;
        Ok(())
    }

    /// Remove um versículo visitado pelo id (#30).
    pub fn remover_historico_versiculo(&self, id: i64) -> Result<()> {
        let tx = self.conn.unchecked_transaction()?;
        tx.execute(
            "DELETE FROM historico_versiculos WHERE id = ?1",
            params![id],
        )?;
        tx.commit()?;
        if self.ultimo_registrado.get() == Some(id) {
            self.ultimo_registrado.set(None);
        }
        Ok(())
    }

    /// Limpa os dois históricos sem tocar em favoritos/anotações (#30).
    pub fn limpar_historico(&self) -> Result<()> {
        let tx = self.conn.unchecked_transaction()?;
        tx.execute("DELETE FROM historico_leitura", [])?;
        tx.execute("DELETE FROM historico_versiculos", [])?;
        tx.commit()?;
        self.ultimo_registrado.set(None);
        Ok(())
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

    /// Versículo determinístico do dia (#22).
    ///
    /// O dia do ano escolhe primeiro um dos 66 livros e depois um versículo
    /// dentro dele, de modo que os 366 dias percorrem todos os livros. A mesma
    /// data devolve sempre o mesmo versículo.
    pub fn versiculo_dia(&self) -> Result<Option<(Versiculo, String)>> {
        let livros = self.livros()?;
        if livros.is_empty() {
            return Ok(None);
        }
        let dia_do_ano = Local::now().ordinal() as i64; // 1..=366
        let livro = &livros[indice_versiculo_dia(dia_do_ano, livros.len())];
        let total_livro: i64 = self.conn.query_row(
            "SELECT COUNT(*) FROM versiculos WHERE livro_id = ?1",
            params![livro.id],
            |r| r.get(0),
        )?;
        if total_livro == 0 {
            return Ok(None);
        }
        let offset = offset_versiculo_dia(dia_do_ano, total_livro);
        self.conn
            .query_row(
                "SELECT v.id, v.livro_id, v.capitulo, v.numero, v.texto, l.nome \
                 FROM versiculos v JOIN livros l ON v.livro_id = l.id \
                 WHERE v.livro_id = ?1 ORDER BY v.id LIMIT 1 OFFSET ?2",
                params![livro.id, offset],
                |r| Ok((versiculo_de(r, 0), r.get(5)?)),
            )
            .optional()
            .map_err(Into::into)
    }

    pub fn estatisticas(&self) -> Result<Estatisticas> {
        self.conn
            .query_row(
                "SELECT \
                   (SELECT COUNT(*) FROM versiculos), \
                   (SELECT COUNT(*) FROM livros), \
                   (SELECT COUNT(*) FROM favoritos), \
                   (SELECT COUNT(*) FROM anotacoes), \
                   (SELECT COUNT(*) FROM (SELECT DISTINCT livro_id, capitulo FROM historico_leitura)), \
                   (SELECT MAX(acessado_em) FROM historico_leitura)",
                [],
                |r| {
                    Ok(Estatisticas {
                        total_versiculos: r.get(0)?,
                        total_livros: r.get(1)?,
                        total_favoritos: r.get(2)?,
                        total_anotacoes: r.get(3)?,
                        capitulos_visitados: r.get(4)?,
                        ultimo_acesso: r.get(5)?,
                    })
                },
            )
            .map_err(Into::into)
    }

    pub fn configuracoes(&self) -> Result<Configuracoes> {
        let mut valores: HashMap<String, String> = HashMap::new();
        let mut stmt = self
            .conn
            .prepare("SELECT chave, valor FROM configuracoes")?;
        let linhas =
            stmt.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))?;
        for linha in linhas {
            let (chave, valor) = linha?;
            valores.insert(chave, valor);
        }

        let mut cfg = Configuracoes::default();
        if let Some(v) = valores.get("tema") {
            cfg.tema = parse_tema(v);
        }
        if let Some(v) = valores.get("tamanho_fonte") {
            cfg.tamanho_fonte = parse_tamanho(v);
        }
        if let Some(v) = valores
            .get("familia_fonte")
            .or_else(|| valores.get("familia"))
        {
            cfg.familia_fonte = parse_familia(v);
        }
        if let Some(v) = valores
            .get("mostrar_numeros")
            .or_else(|| valores.get("mostrar_numeros_versiculos"))
        {
            cfg.mostrar_numeros = v.trim().eq_ignore_ascii_case("true") || v.trim() == "1";
        }
        if let Some(v) = valores.get("reduce_motion") {
            cfg.reduce_motion = v.trim().eq_ignore_ascii_case("true") || v.trim() == "1";
        }
        if let Some(v) = valores.get("escala_global") {
            if let Ok(escala) = v.trim().parse::<f32>() {
                cfg.escala_global = escala.clamp(0.5, 3.0);
            }
        }
        if let Some(v) = valores.get("versao_biblia") {
            cfg.versao_biblia = v.clone();
        }
        if let Some(v) = valores.get("backup_automatico") {
            cfg.backup_automatico = v.trim().eq_ignore_ascii_case("true") || v.trim() == "1";
        }
        if let Some(v) = valores.get("notificacao_versiculo_dia") {
            cfg.notificacao_versiculo_dia =
                v.trim().eq_ignore_ascii_case("true") || v.trim() == "1";
        }
        if let Some(v) = valores.get("formato_exportacao") {
            cfg.formato_exportacao = v.clone();
        }
        Ok(cfg)
    }

    pub fn set_configuracao(&self, chave: &str, valor: &str) -> Result<()> {
        self.conn.execute(
            "INSERT OR REPLACE INTO configuracoes (chave, valor) VALUES (?1, ?2)",
            params![chave, valor],
        )?;
        Ok(())
    }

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

        let cfg = self.configuracoes()?;
        let documento = json!({
            "schema_versao": VERSAO_EXPORTACAO,
            "schema_version": VERSAO_EXPORTACAO,
            "favoritos": favoritos,
            "anotacoes": anotacoes,
            "historico": historico,
            "historico_versiculos": historico_versiculos,
            "configuracoes": {
                "tema": tema_para_str(cfg.tema),
                "tamanho_fonte": tamanho_para_str(cfg.tamanho_fonte),
                "familia_fonte": familia_para_str(cfg.familia_fonte),
                "mostrar_numeros": cfg.mostrar_numeros,
                "versao_biblia": cfg.versao_biblia,
                "backup_automatico": cfg.backup_automatico,
                "notificacao_versiculo_dia": cfg.notificacao_versiculo_dia,
                "formato_exportacao": cfg.formato_exportacao,
            },
        });
        let conteudo = serde_json::to_string_pretty(&documento)?;
        std::fs::write(caminho, conteudo)?;
        Ok(())
    }

    /// Linhas legíveis de favoritos e anotações, com referências em pt-BR (#31).
    fn linhas_relatorio(&self) -> Result<Vec<String>> {
        let mut linhas = Vec::new();
        for favorito in self.favoritos()? {
            linhas.push(format!(
                "{} — {}",
                crate::util::referencia(
                    &favorito.abreviacao,
                    favorito.capitulo,
                    favorito.versiculo_numero
                ),
                favorito.texto
            ));
        }
        for anotacao in self.anotacoes()? {
            linhas.push(format!(
                "{} — {}: {}",
                crate::util::referencia(
                    &anotacao.abreviacao,
                    anotacao.capitulo,
                    anotacao.versiculo_numero
                ),
                anotacao.titulo,
                anotacao.conteudo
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

    /// Copia o banco para `backups/` com rotação de 7 arquivos (#31).
    /// Retorna `None` quando o banco é em memória. Quem decide se o backup
    /// automático está ligado é o chamador (`BibliaApp`), via configurações.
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
        std::fs::create_dir_all(&backups)?;
        let destino = backups.join(format!(
            "biblia-{}.db",
            chrono::Local::now().format("%Y-%m-%d")
        ));
        std::fs::copy(&origem, &destino)?;

        let mut arquivos: Vec<_> = std::fs::read_dir(&backups)?
            .filter_map(|e| e.ok())
            .filter(|e| {
                e.file_name().to_string_lossy().starts_with("biblia-")
                    && e.path().extension().is_some_and(|ext| ext == "db")
            })
            .collect();
        arquivos.sort_by_key(|e| e.metadata().and_then(|m| m.modified()).ok());
        while arquivos.len() > 7 {
            if let Some(antigo) = arquivos.first() {
                let _ = std::fs::remove_file(antigo.path());
            }
            arquivos.remove(0);
        }
        Ok(Some(destino))
    }

    /// Importa um arquivo produzido por [`Self::exportar`] (#23).
    ///
    /// Valida a versão do schema (exports sem a chave são tratados como
    /// versão 1) e substitui favoritos, anotações, configurações e histórico
    /// em uma única transação, com rollback em qualquer erro. O texto
    /// bíblico nunca é apagado.
    pub fn importar(&self, caminho: &Path) -> Result<()> {
        let conteudo = std::fs::read_to_string(caminho)?;
        let documento: Value = serde_json::from_str(&conteudo)?;
        let objeto = documento.as_object().ok_or_else(|| {
            BibliaError::Outro("arquivo de importação deve ser um objeto JSON".into())
        })?;
        let versao = versao_exportacao(objeto)?;
        if versao != VERSAO_EXPORTACAO {
            return Err(BibliaError::Outro(format!(
                "versão de schema {versao} não suportada (esperada {VERSAO_EXPORTACAO})"
            )));
        }

        let tx = self.conn.unchecked_transaction()?;
        tx.execute("DELETE FROM favoritos", [])?;
        tx.execute("DELETE FROM anotacoes", [])?;
        tx.execute("DELETE FROM historico_leitura", [])?;
        tx.execute("DELETE FROM historico_versiculos", [])?;

        for (i, item) in lista(&documento, "favoritos")?.iter().enumerate() {
            let ctx = format!("favoritos[{i}]");
            let obj = item
                .as_object()
                .ok_or_else(|| BibliaError::Outro(format!("{ctx}: esperado um objeto")))?;
            let versiculo_id = campo_id(obj, "versiculo_id", &ctx)?;
            existe_versiculo(&tx, versiculo_id, &ctx)?;
            tx.execute(
                "INSERT OR REPLACE INTO favoritos (id, versiculo_id, criado_em) \
                 VALUES (?1, ?2, COALESCE(?3, CURRENT_TIMESTAMP))",
                params![
                    obj.get("id").and_then(Value::as_i64),
                    versiculo_id,
                    obj.get("criado_em").and_then(Value::as_str),
                ],
            )?;
        }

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
        }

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

        if let Some(config) = documento.get("configuracoes") {
            let config = config.as_object().ok_or_else(|| {
                BibliaError::Outro("campo 'configuracoes' deve ser um objeto".into())
            })?;
            for (chave, valor) in config {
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

        tx.commit()?;
        self.ultimo_registrado.set(None);
        checkpoint_wal(&self.conn)?;
        Ok(())
    }
}

// ---------------------------------------------------------------------------
// Auxiliares

/// Diretório/`biblia.db` padrão, compartilhado por `open()` e
/// `abrir_com_progresso()` para não duplicar a lógica de inicialização.
fn caminho_padrao() -> Result<PathBuf> {
    let diretorio = dirs::data_local_dir()
        .ok_or_else(|| BibliaError::Outro("diretório local de dados indisponível".into()))?
        .join("biblia-sagrada");
    std::fs::create_dir_all(&diretorio)?;
    Ok(diretorio.join("biblia.db"))
}

/// Escolhe um livro (índice 0..n_livros) para cada dia do ano. Distribuir
/// primeiro entre os livros garante que os 66 sejam visitados ao longo do ano;
/// projetar o dia diretamente nos 31.102 versículos deixava alguns de fora.
fn indice_versiculo_dia(dia_do_ano: i64, n_livros: usize) -> usize {
    if n_livros == 0 {
        return 0;
    }
    let dia = dia_do_ano.clamp(1, 366);
    (((dia - 1) as usize * n_livros) / 366).min(n_livros - 1)
}

/// Deslocamento determinístico dentro do livro escolhido para o dia.
fn offset_versiculo_dia(dia_do_ano: i64, total_versos: i64) -> i64 {
    if total_versos <= 0 {
        return 0;
    }
    (dia_do_ano.clamp(1, 366) * 7919) % total_versos
}

/// Insere uma chave de resolução de livro sem rebaixar prioridades já definidas.
fn registrar_chave(
    chaves: &mut HashMap<String, (i64, u8)>,
    chave: String,
    id: i64,
    prioridade: u8,
) {
    match chaves.get_mut(&chave) {
        Some(atual) if atual.1 >= prioridade => {}
        _ => {
            chaves.insert(chave, (id, prioridade));
        }
    }
}

/// Força a truncação do `-wal` sem alterar `synchronous=NORMAL` (#43).
fn checkpoint_wal(conn: &Connection) -> Result<()> {
    conn.execute_batch("PRAGMA wal_checkpoint(TRUNCATE);")?;
    Ok(())
}

/// Lista JSON opcional: chave ausente/nula equivale a lista vazia (exports antigos).
const LISTA_VAZIA: &[Value] = &[];

fn lista<'a>(documento: &'a Value, chave: &str) -> Result<&'a [Value]> {
    match documento.get(chave) {
        None | Some(Value::Null) => Ok(LISTA_VAZIA),
        Some(Value::Array(v)) => Ok(v.as_slice()),
        Some(_) => Err(BibliaError::Outro(format!(
            "campo '{chave}' deveria ser uma lista"
        ))),
    }
}

/// Lê a versão de um export; aceita as grafias usadas pelo app e pelo legado.
/// Sem chave, o arquivo é considerado versão 1.
fn versao_exportacao(objeto: &serde_json::Map<String, Value>) -> Result<u32> {
    for chave in [
        "schema_versao",
        "schema_version",
        "versao_schema",
        "versao",
        "version",
    ] {
        let Some(valor) = objeto.get(chave) else {
            continue;
        };
        if valor.is_null() {
            continue;
        }
        let texto = match valor {
            Value::Number(n) => n.to_string(),
            Value::String(s) => s.trim().to_string(),
            _ => {
                return Err(BibliaError::Outro(format!(
                    "campo '{chave}' de versão de schema inválido"
                )))
            }
        };
        return texto
            .parse::<u32>()
            .map_err(|_| BibliaError::Outro(format!("versão de schema inválida: {texto}")));
    }
    Ok(1)
}

fn campo_id(obj: &serde_json::Map<String, Value>, chave: &str, ctx: &str) -> Result<i64> {
    obj.get(chave)
        .and_then(Value::as_i64)
        .filter(|&n| n > 0)
        .ok_or_else(|| {
            BibliaError::Outro(format!(
                "{ctx}: campo '{chave}' deve ser um inteiro positivo"
            ))
        })
}

fn campo_texto(obj: &serde_json::Map<String, Value>, chave: &str, ctx: &str) -> Result<String> {
    obj.get(chave)
        .and_then(Value::as_str)
        .map(str::to_string)
        .ok_or_else(|| BibliaError::Outro(format!("{ctx}: campo '{chave}' deve ser texto")))
}

fn existe_versiculo(conn: &Connection, id: i64, ctx: &str) -> Result<()> {
    let existe: i64 = conn.query_row(
        "SELECT EXISTS(SELECT 1 FROM versiculos WHERE id = ?1)",
        params![id],
        |r| r.get(0),
    )?;
    if existe == 0 {
        return Err(BibliaError::Outro(format!(
            "{ctx}: versículo {id} não existe"
        )));
    }
    Ok(())
}

fn inserir_configuracoes_padrao(conn: &Connection) -> Result<()> {
    for &(chave, valor) in CONFIG_PADRAO {
        conn.execute(
            "INSERT OR IGNORE INTO configuracoes (chave, valor) VALUES (?1, ?2)",
            params![chave, valor],
        )?;
    }
    Ok(())
}

fn importar_kja(conn: &Connection) -> Result<()> {
    let (livros, capitulos, versiculos) = seed::carregar_tudo()?;
    let tx = conn.unchecked_transaction()?;
    {
        let mut stmt = tx.prepare(
            "INSERT INTO livros (id, nome, abreviacao, testamento, ordem, capitulos_total) \
             VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
        )?;
        for l in &livros {
            stmt.execute(params![
                l.id,
                l.nome.as_str(),
                l.abreviacao.as_str(),
                l.testamento.as_str(),
                l.ordem,
                l.capitulos_total
            ])?;
        }
    }
    {
        let mut stmt = tx.prepare(
            "INSERT INTO capitulos (livro_id, numero, versiculos_total) VALUES (?1, ?2, ?3)",
        )?;
        for c in &capitulos {
            stmt.execute(params![c.livro_id, c.numero, c.versiculos_total])?;
        }
    }
    {
        let mut stmt = tx.prepare(
            "INSERT INTO versiculos (id, livro_id, capitulo, numero, texto) \
             VALUES (?1, ?2, ?3, ?4, ?5)",
        )?;
        inserir_versiculos(&mut stmt, &versiculos)?;
    }
    tx.commit()?;
    Ok(())
}

fn inserir_versiculos(
    stmt: &mut rusqlite::Statement<'_>,
    versiculos: &[VersiculoSeed],
) -> Result<()> {
    for v in versiculos {
        stmt.execute(params![
            v.id,
            v.livro_id,
            v.capitulo,
            v.numero,
            v.texto.as_str()
        ])?;
    }
    Ok(())
}

/// Reindexação manual (o `rebuild` nativo quebra com colunas de nome diferente
/// das da tabela `versiculos`, conforme observado no SQLite 3.45).
fn popular_fts(conn: &Connection) -> Result<()> {
    conn.execute(
        "INSERT INTO versiculos_fts(rowid, livro_nome, capitulo, numero, texto) \
         SELECT v.id, l.nome, v.capitulo, v.numero, v.texto \
         FROM versiculos v JOIN livros l ON l.id = v.livro_id",
        [],
    )?;
    Ok(())
}

fn versiculo_de(r: &rusqlite::Row<'_>, base: usize) -> Versiculo {
    Versiculo {
        id: r.get(base).unwrap_or_default(),
        livro_id: r.get(base + 1).unwrap_or_default(),
        capitulo: r.get(base + 2).unwrap_or_default(),
        numero: r.get(base + 3).unwrap_or_default(),
        texto: r.get(base + 4).unwrap_or_default(),
    }
}

fn anotacao_de(r: &rusqlite::Row<'_>, base: usize) -> Anotacao {
    Anotacao {
        id: r.get(base).unwrap_or_default(),
        versiculo_id: r.get(base + 1).unwrap_or_default(),
        titulo: r.get(base + 2).unwrap_or_default(),
        conteudo: r.get(base + 3).unwrap_or_default(),
        criado_em: r.get(base + 4).unwrap_or_default(),
        atualizado_em: r.get(base + 5).unwrap_or_default(),
        livro_nome: r.get(base + 6).unwrap_or_default(),
        abreviacao: r.get(base + 7).unwrap_or_default(),
        capitulo: r.get(base + 8).unwrap_or_default(),
        versiculo_numero: r.get(base + 9).unwrap_or_default(),
        texto: r.get(base + 10).unwrap_or_default(),
    }
}

fn parse_testamento(s: &str) -> Testamento {
    if s.eq_ignore_ascii_case("novo") {
        Testamento::Novo
    } else {
        Testamento::Antigo
    }
}

fn parse_tema(s: &str) -> Tema {
    match s.trim().to_ascii_lowercase().as_str() {
        "escuro" => Tema::Escuro,
        "sistema" => Tema::Sistema,
        "alto_contraste" | "alto-contraste" | "alto contraste" | "contraste" => Tema::AltoContraste,
        _ => Tema::Claro,
    }
}

fn parse_tamanho(s: &str) -> TamanhoFonte {
    let normalizado = s.trim().to_ascii_lowercase().replace(['-', ' '], "_");
    match normalizado.as_str() {
        "pequena" => TamanhoFonte::Pequena,
        "grande" => TamanhoFonte::Grande,
        "extra_grande" => TamanhoFonte::ExtraGrande,
        _ => TamanhoFonte::Media,
    }
}

fn parse_familia(s: &str) -> FamiliaFonte {
    match s.trim().to_ascii_lowercase().as_str() {
        "sans" | "system-ui" | "systemui" => FamiliaFonte::Sans,
        "mono" | "monospace" => FamiliaFonte::Mono,
        _ => FamiliaFonte::Serif,
    }
}

fn tema_para_str(t: Tema) -> &'static str {
    match t {
        Tema::Claro => "claro",
        Tema::Escuro => "escuro",
        Tema::Sistema => "sistema",
        Tema::AltoContraste => "alto_contraste",
    }
}

fn tamanho_para_str(t: TamanhoFonte) -> &'static str {
    match t {
        TamanhoFonte::Pequena => "pequena",
        TamanhoFonte::Media => "media",
        TamanhoFonte::Grande => "grande",
        TamanhoFonte::ExtraGrande => "extra_grande",
    }
}

fn familia_para_str(f: FamiliaFonte) -> &'static str {
    match f {
        FamiliaFonte::Serif => "serif",
        FamiliaFonte::Sans => "sans",
        FamiliaFonte::Mono => "mono",
    }
}

/// Filtros opcionais de busca (#60), seguros para interpolação (i64/enums).
fn filtros_busca(
    livro_id: Option<i64>,
    testamento: Option<Testamento>,
    escopo: EscopoBusca,
) -> String {
    let mut sql = String::new();
    if let Some(id) = livro_id {
        sql.push_str(&format!(" AND v.livro_id = {id}"));
    }
    if let Some(t) = testamento {
        sql.push_str(&format!(" AND l.testamento = '{}'", t.as_str()));
    }
    match escopo {
        EscopoBusca::Versiculos => {}
        EscopoBusca::Favoritos => {
            sql.push_str(" AND v.id IN (SELECT versiculo_id FROM favoritos)");
        }
        EscopoBusca::Anotacoes => {
            sql.push_str(" AND v.id IN (SELECT versiculo_id FROM anotacoes)");
        }
        EscopoBusca::Todos => {
            sql.push_str(
                " AND (v.id IN (SELECT versiculo_id FROM favoritos)                  OR v.id IN (SELECT versiculo_id FROM anotacoes))",
            );
        }
    }
    sql
}

/// `LIMIT ? OFFSET ?` (#60); `limite == 0` = sem limite.
fn paginacao_sql(limite: u32, offset: u32) -> String {
    if limite == 0 {
        if offset == 0 {
            String::new()
        } else {
            format!(" LIMIT -1 OFFSET {offset}")
        }
    } else {
        format!(" LIMIT {limite} OFFSET {offset}")
    }
}

/// Monta `ResultadoPagina` com `total` real e `total_paginas` (#60).
fn montar_pagina(
    itens: Vec<ResultadoBusca>,
    total: i64,
    pagina: u32,
    limite: u32,
    offset: u32,
) -> ResultadoPagina {
    let total_paginas = if limite == 0 || total <= 0 {
        1
    } else {
        (((total as u32).saturating_add(limite - 1)) / limite).max(1)
    };
    ResultadoPagina {
        itens,
        total: total.max(0),
        pagina,
        limite,
        offset,
        total_paginas,
    }
}

/// Palavras formadas por caracteres alfanuméricos (Unicode), descartando pontuação.
fn palavras(s: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut atual = String::new();
    for c in s.chars() {
        if c.is_alphanumeric() {
            atual.push(c);
        } else if !atual.is_empty() {
            out.push(std::mem::take(&mut atual));
        }
    }
    if !atual.is_empty() {
        out.push(atual);
    }
    out
}

/// Expressão MATCH: termos ligados por AND, ou frase entre aspas na busca exata.
/// A sanitização remove operadores do FTS5 e duplica aspas (escape da sintaxe).
fn consulta_fts(termo: &str, exata: bool) -> Option<String> {
    let partes = palavras(termo);
    if partes.is_empty() {
        return None;
    }
    // #60 `normalizar` consistente (minúsculas sem diacríticos), como no
    // SQL/fallback e no app; o tokenizer unicode61 já é tolerante. Escapa aspas.
    let escapadas: Vec<String> = partes
        .iter()
        .map(|p| normalizar(p).replace('"', "\"\""))
        .collect();
    if exata {
        Some(format!("\"{}\"", escapadas.join(" ")))
    } else {
        Some(escapadas.join(" AND "))
    }
}

fn escapar_like(s: &str) -> String {
    s.replace('\\', "\\\\")
        .replace('%', "\\%")
        .replace('_', "\\_")
}

fn literal_sql(s: &str) -> String {
    format!("'{}'", s.replace('\'', "''"))
}

// ---------------------------------------------------------------------------
// Testes (banco em memória)

#[cfg(test)]
mod testes {
    use super::*;

    fn servico() -> SqliteBibliaService {
        SqliteBibliaService::open_in_memory().expect("abrir banco em memória")
    }

    #[test]
    fn contagem_e_schema() {
        let s = servico();
        let stats = s.estatisticas().unwrap();
        assert_eq!(stats.total_livros, 66);
        assert_eq!(stats.total_versiculos, 31_102);
        let capitulos: i64 = s
            .conn
            .query_row("SELECT COUNT(*) FROM capitulos", [], |r| r.get(0))
            .unwrap();
        assert_eq!(capitulos, 1_189);
        let user_version: i32 = s
            .conn
            .query_row("PRAGMA user_version", [], |r| r.get(0))
            .unwrap();
        assert_eq!(user_version, 1);
    }

    #[test]
    fn genesis_1_1() {
        let s = servico();
        let livros = s.livros().unwrap();
        assert_eq!(livros.len(), 66);
        let gn = livros.iter().find(|l| l.abreviacao == "Gn").unwrap();
        assert_eq!(gn.nome, "Gênesis");
        assert_eq!(gn.testamento, Testamento::Antigo);
        let versos = s.versiculos(gn.id, 1).unwrap();
        assert_eq!(versos[0].numero, 1);
        assert_eq!(
            versos[0].texto,
            "No princípio, Deus criou os céus e a terra."
        );
        let (v, nome) = s.versiculo(versos[0].id).unwrap().unwrap();
        assert_eq!(nome, "Gênesis");
        assert_eq!(v.texto, versos[0].texto);
    }

    #[test]
    fn busca_deus_e_acentos() {
        let s = servico();
        let resultados = s.buscar("Deus", None, None, false).unwrap();
        assert!(!resultados.is_empty());
        // #60: `buscar` não trunca mais em 100 silenciosamente; `buscar_paginado`
        // devolve `total`. Sem limite aqui.
        assert!(resultados
            .iter()
            .all(|r| r.texto.to_ascii_lowercase().contains("deus")));

        let exata = s.buscar("No princípio", None, None, true).unwrap();
        assert!(!exata.is_empty());

        // unicode61 remove_diacritics 2: "cancao" encontra "canção".
        // No fallback LIKE (sem FTS5) a correspondência de acentos não é garantida.
        if s.fts {
            let sem_acento = s.buscar("cancao", None, None, false).unwrap();
            assert!(sem_acento.iter().any(|r| r.texto.contains("canção")));
        }

        let livros = s.livros().unwrap();
        let gn = livros.iter().find(|l| l.abreviacao == "Gn").unwrap();
        let filtrados = s.buscar("Deus", Some(gn.id), None, false).unwrap();
        assert!(!filtrados.is_empty());
        assert!(filtrados.iter().all(|r| r.abreviacao == "Gn"));

        let nt = s
            .buscar("Deus", None, Some(Testamento::Novo), false)
            .unwrap();
        assert!(!nt.is_empty());
        assert!(nt.iter().all(|r| r.testamento == Testamento::Novo));
    }

    #[test]
    fn busca_paginada_total_bm25_e_escopo() {
        let s = servico();

        // total real, sem truncamento silencioso; relevância bm25.
        let pagina1 = s
            .buscar_paginado(
                "Deus",
                None,
                None,
                false,
                EscopoBusca::Versiculos,
                Paginacao::nova(1, 5),
            )
            .unwrap();
        assert_eq!(pagina1.itens.len(), 5.min(pagina1.total.max(0) as usize));
        assert!(pagina1.total >= 5);
        assert_eq!(pagina1.limite, 5);
        assert_eq!(pagina1.offset, 0);
        assert_eq!(pagina1.pagina, 1);
        assert!(pagina1.total_paginas >= 1);

        // pagina/limite/offset: página 2 não repete a página 1.
        let pagina2 = s
            .buscar_paginado(
                "Deus",
                None,
                None,
                false,
                EscopoBusca::Versiculos,
                Paginacao::nova(2, 5),
            )
            .unwrap();
        assert_eq!(pagina2.offset, 5);
        assert_eq!(pagina2.total, pagina1.total);
        if pagina1.total > 5 {
            let ids1: Vec<i64> = pagina1.itens.iter().map(|r| r.versiculo_id).collect();
            let ids2: Vec<i64> = pagina2.itens.iter().map(|r| r.versiculo_id).collect();
            assert!(ids1.iter().all(|id| !ids2.contains(id)));
        }

        // offset explícito sobrepõe página.
        let com_offset = s
            .buscar_paginado(
                "Deus",
                None,
                None,
                false,
                EscopoBusca::Versiculos,
                Paginacao::offset(5, 5),
            )
            .unwrap();
        assert_eq!(com_offset.offset, 5);

        // escopo opcional: favoritos.
        let primeiro = s
            .buscar("Deus", None, None, false)
            .unwrap()
            .into_iter()
            .next()
            .unwrap();
        s.toggle_favorito(primeiro.versiculo_id).unwrap();
        let so_favoritos = s
            .buscar_paginado(
                "Deus",
                None,
                None,
                false,
                EscopoBusca::Favoritos,
                Paginacao::default(),
            )
            .unwrap();
        assert!(!so_favoritos.itens.is_empty());
        assert!(so_favoritos
            .itens
            .iter()
            .all(|r| r.versiculo_id == primeiro.versiculo_id));

        // escopo opcional: anotacoes (e casamento no conteúdo normalizado).
        s.salvar_anotacao(primeiro.versiculo_id, "Título", "Reflexão sobre Deus")
            .unwrap();
        let so_anotacoes = s
            .buscar_paginado(
                "Deus",
                None,
                None,
                false,
                EscopoBusca::Anotacoes,
                Paginacao::default(),
            )
            .unwrap();
        assert!(!so_anotacoes.itens.is_empty());

        // `normalizar` consistente também na busca em anotações (sem acento).
        let anotacoes = s
            .buscar_anotacoes("reflexao", Paginacao::default())
            .unwrap();
        assert!(!anotacoes.itens.is_empty());
        assert!(anotacoes.total >= 1);
    }

    #[test]
    fn busca_favoritos_normaliza_acentos() {
        let s = servico();
        let versiculos = s.versiculos(1, 1).unwrap();
        let alvo = versiculos.first().unwrap().id;
        s.toggle_favorito(alvo).unwrap();
        // buscar_favoritos usa `normalizar` (minúsculas sem diacríticos):
        // "principio" encontra "princípio".
        let r = s
            .buscar_favoritos("principio", Paginacao::default())
            .unwrap();
        assert!(
            r.total >= 1,
            "esperava match normalizado, total={}",
            r.total
        );
        assert!(r.itens.iter().any(|x| x.versiculo_id == alvo));
    }

    #[test]
    fn toggle_favorito() {
        let s = servico();
        assert!(!s.is_favorito(1).unwrap());
        assert!(s.toggle_favorito(1).unwrap());
        assert!(s.is_favorito(1).unwrap());
        let favoritos = s.favoritos().unwrap();
        assert_eq!(favoritos.len(), 1);
        assert_eq!(favoritos[0].versiculo_id, 1);
        assert_eq!(favoritos[0].abreviacao, "Gn");
        assert_eq!(favoritos[0].testamento, Testamento::Antigo);
        assert!(!s.toggle_favorito(1).unwrap());
        assert!(s.favoritos().unwrap().is_empty());
    }

    #[test]
    fn crud_anotacao() {
        let s = servico();
        s.salvar_anotacao(1, "Estudo", "Observação inicial")
            .unwrap();
        let todas = s.anotacoes().unwrap();
        assert_eq!(todas.len(), 1);
        assert_eq!(todas[0].titulo, "Estudo");
        assert_eq!(todas[0].abreviacao, "Gn");
        assert_eq!(
            todas[0].texto,
            "No princípio, Deus criou os céus e a terra."
        );
        let id = todas[0].id;
        assert_eq!(s.anotacoes_versiculo(1).unwrap().len(), 1);

        s.atualizar_anotacao(id, "Revisado", "Texto novo").unwrap();
        let atualizada = &s.anotacoes().unwrap()[0];
        assert_eq!(atualizada.titulo, "Revisado");
        assert_eq!(atualizada.conteudo, "Texto novo");

        s.remover_anotacao(id).unwrap();
        assert!(s.anotacoes().unwrap().is_empty());
        assert!(s.anotacoes_versiculo(1).unwrap().is_empty());
    }

    #[test]
    fn historico_e_configuracoes() {
        let s = servico();
        let cfg = s.configuracoes().unwrap();
        assert_eq!(cfg.tema, Tema::Claro);
        assert_eq!(cfg.tamanho_fonte, TamanhoFonte::Media);
        assert_eq!(cfg.familia_fonte, FamiliaFonte::Serif);
        assert!(cfg.mostrar_numeros);
        assert_eq!(cfg.versao_biblia, "King James em Português");

        s.set_configuracao("tema", "escuro").unwrap();
        s.set_configuracao("tema", "sistema").unwrap();
        assert_eq!(s.configuracoes().unwrap().tema, Tema::Sistema);

        for cap in 1..=60 {
            s.registrar_historico(1, cap).unwrap();
        }
        s.registrar_historico(1, 1).unwrap();
        let total: i64 = s
            .conn
            .query_row("SELECT COUNT(*) FROM historico_leitura", [], |r| r.get(0))
            .unwrap();
        assert!(total <= 50);
        let hist = s.historico().unwrap();
        assert!(hist.len() <= 20);
        assert!(hist.iter().all(|h| h.abreviacao == "Gn"));
        let stats = s.estatisticas().unwrap();
        assert_eq!(stats.capitulos_visitados, total);
        assert!(stats.ultimo_acesso.is_some());
    }

    #[test]
    fn versiculo_do_dia() {
        let s = servico();
        let (v, nome) = s.versiculo_dia().unwrap().unwrap();
        assert!(v.id >= 1 && v.id <= 31_102);
        assert!(!nome.is_empty());
        // Determinístico dentro da mesma sessão.
        let (repete, _) = s.versiculo_dia().unwrap().unwrap();
        assert_eq!(v.id, repete.id);
    }

    #[test]
    fn versiculo_do_dia_cobre_todos_os_livros() {
        let mut livros = std::collections::HashSet::new();
        for dia in 1..=366 {
            let indice = indice_versiculo_dia(dia, 66);
            assert!(indice < 66, "dia {dia} fora do intervalo");
            assert_eq!(indice, indice_versiculo_dia(dia, 66));
            let _ = livros.insert(indice); // dias diferentes podem cair no mesmo livro
        }
        assert_eq!(livros.len(), 66, "nem todos os livros foram visitados");
        assert_eq!(indice_versiculo_dia(1, 66), 0);
        assert_eq!(indice_versiculo_dia(366, 66), 65);
    }

    #[test]
    fn historico_de_versiculos_e_dedupe() {
        let s = servico();
        let ids: Vec<i64> = s
            .conn
            .prepare("SELECT id FROM versiculos ORDER BY id LIMIT 3")
            .unwrap()
            .query_map([], |r| r.get(0))
            .unwrap()
            .collect::<std::result::Result<Vec<_>, _>>()
            .unwrap();
        assert_eq!(ids.len(), 3);

        for &id in &ids {
            s.registrar_versiculo(id).unwrap();
        }
        let hist = s.historico_versiculos().unwrap();
        assert_eq!(hist.len(), 3);
        assert_eq!(hist[0].versiculo_id, ids[2]);
        assert_eq!(hist[0].abreviacao, "Gn");
        assert_eq!(hist[0].capitulo, 1);
        assert!(!hist[0].texto.is_empty());
        assert!(!hist[0].acessado_em.is_empty());

        // Acessar de novo o mesmo versículo não duplica a linha e a traz para o topo.
        s.registrar_versiculo(ids[0]).unwrap();
        let hist = s.historico_versiculos().unwrap();
        assert_eq!(hist.len(), 3);
        assert_eq!(hist[0].versiculo_id, ids[0]);
        let total: i64 = s
            .conn
            .query_row("SELECT COUNT(*) FROM historico_versiculos", [], |r| {
                r.get(0)
            })
            .unwrap();
        assert_eq!(total, 3);
    }

    #[test]
    fn registrar_versiculo_segunda_chamada_consecutiva() {
        let s = servico();
        s.registrar_versiculo(1).unwrap();
        let (id, acessado_em): (i64, String) = s
            .conn
            .query_row(
                "SELECT id, acessado_em FROM historico_versiculos WHERE versiculo_id = 1",
                [],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .unwrap();
        let alteracoes = s.conn.total_changes();

        // Segunda chamada seguida (o duplo registro do App): nem INSERT,
        // nem UPDATE de `acessado_em`.
        s.registrar_versiculo(1).unwrap();
        assert_eq!(s.conn.total_changes(), alteracoes);
        let (id_depois, acessado_depois): (i64, String) = s
            .conn
            .query_row(
                "SELECT id, acessado_em FROM historico_versiculos WHERE versiculo_id = 1",
                [],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .unwrap();
        assert_eq!(id_depois, id);
        assert_eq!(acessado_depois, acessado_em);
        let total: i64 = s
            .conn
            .query_row("SELECT COUNT(*) FROM historico_versiculos", [], |r| {
                r.get(0)
            })
            .unwrap();
        assert_eq!(total, 1);

        // Um acesso a outro versículo libera a proteção; reacessar o primeiro
        // volta a movê-lo para o topo (comportamento antigo preservado).
        s.registrar_versiculo(2).unwrap();
        s.registrar_versiculo(1).unwrap();
        assert_eq!(s.historico_versiculos().unwrap()[0].versiculo_id, 1);
        assert_eq!(s.historico_versiculos().unwrap().len(), 2);
    }

    #[test]
    fn historico_de_versiculos_limite_50() {
        let s = servico();
        let ids: Vec<i64> = s
            .conn
            .prepare("SELECT id FROM versiculos ORDER BY id LIMIT 60")
            .unwrap()
            .query_map([], |r| r.get(0))
            .unwrap()
            .collect::<std::result::Result<Vec<_>, _>>()
            .unwrap();
        for id in &ids {
            s.registrar_versiculo(*id).unwrap();
        }
        let total: i64 = s
            .conn
            .query_row("SELECT COUNT(*) FROM historico_versiculos", [], |r| {
                r.get(0)
            })
            .unwrap();
        assert_eq!(total, 50);
        let hist = s.historico_versiculos().unwrap();
        assert_eq!(hist.len(), 20);
        assert_eq!(hist[0].versiculo_id, ids[59]);
    }

    #[test]
    fn busca_por_referencia_genesis_5_2() {
        let s = servico();
        for termo in [
            "Gênesis 5,2",
            "Genesis 5:2",
            "Gn 5 2",
            "gn 5, versículo 2",
            "Gênesis capítulo 5 versículo 2",
            "Gênesis 5 vers 2",
            "Gênesis cap. 5 v. 2",
            "  gênEsIs   5 , 2  ",
        ] {
            let r = s.buscar_por_referencia(termo).unwrap();
            assert_eq!(r.len(), 1, "termo: {termo}");
            assert_eq!(r[0].abreviacao, "Gn", "termo: {termo}");
            assert_eq!(r[0].capitulo, 5, "termo: {termo}");
            assert_eq!(r[0].versiculo_numero, 2, "termo: {termo}");
        }
    }

    #[test]
    fn busca_por_referencia_outros_livros() {
        let s = servico();

        let gn = s.buscar_por_referencia("Gn 1:1").unwrap();
        assert_eq!(gn.len(), 1);
        assert_eq!(gn[0].versiculo_id, 1);
        assert_eq!(gn[0].texto, "No princípio, Deus criou os céus e a terra.");

        let jo = s.buscar_por_referencia("Jo 3:16").unwrap();
        assert_eq!(jo.len(), 1);
        assert_eq!(jo[0].abreviacao, "Jo");
        assert_eq!(jo[0].capitulo, 3);
        assert_eq!(jo[0].versiculo_numero, 16);
        assert!(jo[0].texto.contains("Deus amou"));

        let sl = s.buscar_por_referencia("Sl 23:1").unwrap();
        assert_eq!(sl.len(), 1);
        assert_eq!(sl[0].abreviacao, "Sl");

        let mt = s.buscar_por_referencia("Mateus 15,3").unwrap();
        assert_eq!(mt.len(), 1);
        assert_eq!(mt[0].abreviacao, "Mt");

        let ap = s.buscar_por_referencia("Apocalipse 1:1").unwrap();
        assert_eq!(ap.len(), 1);
        assert_eq!(ap[0].abreviacao, "Ap");
    }

    #[test]
    fn busca_por_referencia_capitulo() {
        let s = servico();
        for termo in [
            "Gn 1",
            "Gênesis capítulo 1",
            "Genesis cap 1",
            "gn caps. 1",
            "  GÊNESIS  1  ",
        ] {
            let r = s.buscar_por_referencia(termo).unwrap();
            assert_eq!(r.len(), 10, "termo: {termo}");
            assert!(r.iter().all(|v| v.abreviacao == "Gn"), "termo: {termo}");
            assert!(r.iter().all(|v| v.capitulo == 1), "termo: {termo}");
            assert_eq!(r[0].versiculo_numero, 1, "termo: {termo}");
            assert_eq!(r[9].versiculo_numero, 10, "termo: {termo}");
        }

        // Desempato Jo/João continua valendo sem versículo.
        let jo = s.buscar_por_referencia("Jo 1").unwrap();
        assert!(!jo.is_empty());
        assert!(jo.iter().all(|v| v.abreviacao == "Jo"));

        // Capítulo sem versículo e com versículo coexistem.
        let joao = s.buscar_por_referencia("Jo 3:16").unwrap();
        assert_eq!(joao.len(), 1);
    }

    #[test]
    fn busca_por_referencia_invalida() {
        let s = servico();
        for termo in [
            "", "xyz 1:1", "Gn 0", "Gn 999", "Gn 999:1", "Gn 1:999", "cap. 5", "v. 2", "123",
        ] {
            assert!(
                s.buscar_por_referencia(termo).unwrap().is_empty(),
                "termo: {termo}"
            );
        }
    }

    fn caminho_temp(nome: &str) -> std::path::PathBuf {
        use std::sync::atomic::{AtomicU64, Ordering};
        static SEQUENCIA: AtomicU64 = AtomicU64::new(0);
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let id = SEQUENCIA.fetch_add(1, Ordering::Relaxed);
        std::env::temp_dir().join(format!(
            "biblia-sagrada-{}-{nanos}-{id}-{nome}",
            std::process::id()
        ))
    }

    fn remover_temp(caminho: &std::path::Path) {
        for sufixo in ["", "-wal", "-shm"] {
            let mut nome = caminho.as_os_str().to_os_string();
            nome.push(sufixo);
            let _ = std::fs::remove_file(std::path::PathBuf::from(nome));
        }
    }

    #[test]
    fn importar_exportar_round_trip() {
        let origem = servico();
        origem.toggle_favorito(1).unwrap();
        origem.toggle_favorito(500).unwrap();
        origem
            .salvar_anotacao(3, "Estudo", "Anotação de teste")
            .unwrap();
        origem.set_configuracao("tema", "escuro").unwrap();
        origem.set_configuracao("tamanho_fonte", "grande").unwrap();
        origem.set_configuracao("mostrar_numeros", "false").unwrap();
        origem.registrar_historico(1, 2).unwrap();
        origem.registrar_historico(40, 3).unwrap();
        origem.registrar_versiculo(7).unwrap();

        let caminho = caminho_temp("round-trip.json");
        origem.exportar(&caminho).unwrap();
        let conteudo = std::fs::read_to_string(&caminho).unwrap();
        let json: Value = serde_json::from_str(&conteudo).unwrap();
        assert_eq!(json["schema_versao"], 1);
        assert_eq!(json["schema_version"], 1);
        assert_eq!(json["favoritos"].as_array().unwrap().len(), 2);
        assert_eq!(json["anotacoes"].as_array().unwrap().len(), 1);
        assert_eq!(json["historico"].as_array().unwrap().len(), 2);
        assert_eq!(json["historico_versiculos"].as_array().unwrap().len(), 1);

        let destino = servico();
        destino.importar(&caminho).unwrap();

        let favoritos = destino.favoritos().unwrap();
        assert_eq!(favoritos.len(), 2);
        assert!(favoritos.iter().any(|f| f.versiculo_id == 1));
        assert!(favoritos.iter().any(|f| f.versiculo_id == 500));
        assert_eq!(destino.anotacoes().unwrap()[0].titulo, "Estudo");
        assert_eq!(
            destino.anotacoes().unwrap()[0].conteudo,
            "Anotação de teste"
        );
        let cfg = destino.configuracoes().unwrap();
        assert_eq!(cfg.tema, Tema::Escuro);
        assert_eq!(cfg.tamanho_fonte, TamanhoFonte::Grande);
        assert!(!cfg.mostrar_numeros);
        assert_eq!(destino.historico().unwrap().len(), 2);
        let versiculos = destino.historico_versiculos().unwrap();
        assert_eq!(versiculos.len(), 1);
        assert_eq!(versiculos[0].versiculo_id, 7);
        // O texto bíblico não é tocado pela importação.
        assert_eq!(destino.estatisticas().unwrap().total_versiculos, 31_102);

        remover_temp(&caminho);
    }

    #[test]
    fn importar_valida_versao_e_reverte_erro() {
        let s = servico();
        let caminho = caminho_temp("invalido.json");

        std::fs::write(&caminho, r#"{"schema_versao": 2, "favoritos": []}"#).unwrap();
        let erro = s.importar(&caminho).unwrap_err().to_string();
        assert!(erro.contains("versão"), "{erro}");

        std::fs::write(
            &caminho,
            r#"{"schema_versao": 1, "favoritos": [
                {"id": 1, "versiculo_id": 1},
                {"id": 2, "versiculo_id": 999999}
            ]}"#,
        )
        .unwrap();
        assert!(s.importar(&caminho).is_err());
        assert!(s.favoritos().unwrap().is_empty(), "rollback não funcionou");

        // Export antigo, sem chave de versão, é lido como versão 1.
        std::fs::write(
            &caminho,
            r#"{"favoritos": [{"id": 1, "versiculo_id": 1}],
                "anotacoes": [], "configuracoes": {"tema": "escuro"}}"#,
        )
        .unwrap();
        s.importar(&caminho).unwrap();
        assert_eq!(s.favoritos().unwrap().len(), 1);
        assert_eq!(s.configuracoes().unwrap().tema, Tema::Escuro);

        remover_temp(&caminho);
    }

    #[test]
    fn importacao_inicial_em_lote_com_wal() {
        let caminho = caminho_temp("biblia.db");
        let s = SqliteBibliaService::open_path(&caminho).unwrap();
        assert_eq!(s.estatisticas().unwrap().total_versiculos, 31_102);

        // FTS populado uma única vez após o commit, com triggers restabelecidos.
        assert!(!s.buscar("Deus", None, None, false).unwrap().is_empty());
        let triggers: i64 = s
            .conn
            .query_row(
                "SELECT COUNT(*) FROM sqlite_master WHERE type='trigger' \
                 AND name LIKE 'versiculos_%'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        if s.fts {
            assert_eq!(triggers, 3);
        }

        // WAL truncado no fim e durabilidade inalterada.
        let wal = std::path::PathBuf::from(format!("{}-wal", caminho.display()));
        let tamanho_wal = std::fs::metadata(&wal).map(|m| m.len()).unwrap_or(0);
        assert!(tamanho_wal < 64 * 1024, "WAL ficou com {tamanho_wal} bytes");
        let modo: String = s
            .conn
            .query_row("PRAGMA journal_mode", [], |r| r.get(0))
            .unwrap();
        assert_eq!(modo, "wal");
        let sincrono: i64 = s
            .conn
            .query_row("PRAGMA synchronous", [], |r| r.get(0))
            .unwrap();
        assert_eq!(sincrono, 1); // NORMAL

        drop(s);
        remover_temp(&caminho);
    }

    #[test]
    fn exportacao_txt_e_pdf() {
        let s = servico();
        let dir = std::env::temp_dir().join(format!(
            "biblia-export-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        std::fs::create_dir_all(&dir).unwrap();

        let txt = dir.join("favoritos.txt");
        let pdf = dir.join("favoritos.pdf");
        s.exportar_txt(&txt).unwrap();
        s.exportar_pdf(&pdf).unwrap();

        let conteudo_txt = std::fs::read_to_string(&txt).unwrap();
        assert!(conteudo_txt.contains("Bíblia Sagrada"));
        let conteudo_pdf = std::fs::read(&pdf).unwrap();
        assert!(conteudo_pdf.starts_with(b"%PDF-1.4"));
        assert!(conteudo_pdf.ends_with(b"%%EOF\n"));

        // Em banco em memória o backup pode usar o arquivo do perfil local;
        // o importante é não falhar.
        let _ = s.fazer_backup_automatico().unwrap();
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn abrir_com_progresso_importa_66_livros() {
        let caminho = caminho_temp("progresso.db");
        let (mut s, estado) = SqliteBibliaService::abrir_path_com_progresso(&caminho).unwrap();
        assert_eq!(
            estado,
            EstadoImportacao::EmAndamento {
                atual: 0,
                total: 66
            }
        );
        assert_eq!(s.estatisticas().unwrap().total_versiculos, 0);
        assert!(s.livros().unwrap().is_empty());
        // Schema, FTS, índices e configurações já existem antes do primeiro passo.
        assert_eq!(
            s.configuracoes().unwrap().versao_biblia,
            "King James em Português"
        );
        let fts: i64 = s
            .conn
            .query_row(
                "SELECT COUNT(*) FROM sqlite_master \
                 WHERE type='table' AND name='versiculos_fts'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(fts, 1);

        for passo in 1..=65 {
            assert_eq!(
                s.passo_importacao().unwrap(),
                EstadoImportacao::EmAndamento {
                    atual: passo,
                    total: 66
                }
            );
        }
        // O último passo conclui a importação (e é idempotente depois disso).
        assert_eq!(s.passo_importacao().unwrap(), EstadoImportacao::Concluido);
        assert_eq!(s.passo_importacao().unwrap(), EstadoImportacao::Concluido);

        let stats = s.estatisticas().unwrap();
        assert_eq!(stats.total_livros, 66);
        assert_eq!(stats.total_versiculos, 31_102);
        let capitulos: i64 = s
            .conn
            .query_row("SELECT COUNT(*) FROM capitulos", [], |r| r.get(0))
            .unwrap();
        assert_eq!(capitulos, 1_189);
        assert!(!s.buscar("Deus", None, None, false).unwrap().is_empty());
        let triggers: i64 = s
            .conn
            .query_row(
                "SELECT COUNT(*) FROM sqlite_master WHERE type='trigger' \
                 AND name LIKE 'versiculos_%'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        if s.fts {
            assert_eq!(triggers, 3);
        }
        let wal = std::path::PathBuf::from(format!("{}-wal", caminho.display()));
        let tamanho_wal = std::fs::metadata(&wal).map(|m| m.len()).unwrap_or(0);
        assert!(tamanho_wal < 64 * 1024, "WAL ficou com {tamanho_wal} bytes");

        drop(s);
        let (reaberto, estado) = SqliteBibliaService::abrir_path_com_progresso(&caminho).unwrap();
        assert_eq!(estado, EstadoImportacao::Concluido);
        assert_eq!(reaberto.estatisticas().unwrap().total_versiculos, 31_102);
        drop(reaberto);
        remover_temp(&caminho);
    }

    #[test]
    fn passo_importacao_idempotente() {
        let mut s = servico(); // open(): importação síncrona já concluída
        let alteracoes = s.conn.total_changes();
        for _ in 0..3 {
            assert_eq!(s.passo_importacao().unwrap(), EstadoImportacao::Concluido);
        }
        assert_eq!(s.conn.total_changes(), alteracoes);
        assert_eq!(s.estatisticas().unwrap().total_versiculos, 31_102);

        // O mesmo vale para a importação diferida após o último passo.
        let caminho = caminho_temp("idempotente.db");
        let (mut s, estado) = SqliteBibliaService::abrir_path_com_progresso(&caminho).unwrap();
        assert_eq!(
            estado,
            EstadoImportacao::EmAndamento {
                atual: 0,
                total: 66
            }
        );
        for _ in 0..66 {
            let _ = s.passo_importacao().unwrap();
        }
        let alteracoes = s.conn.total_changes();
        for _ in 0..3 {
            assert_eq!(s.passo_importacao().unwrap(), EstadoImportacao::Concluido);
        }
        assert_eq!(s.conn.total_changes(), alteracoes);
        assert_eq!(s.estatisticas().unwrap().total_versiculos, 31_102);
        drop(s);
        remover_temp(&caminho);
    }

    #[test]
    fn crud_historico() {
        let s = servico();
        s.toggle_favorito(1).unwrap();
        s.salvar_anotacao(1, "Estudo", "Anotação").unwrap();
        s.registrar_historico(1, 1).unwrap();
        s.registrar_historico(40, 3).unwrap();
        s.registrar_versiculo(7).unwrap();
        s.registrar_versiculo(8).unwrap();

        let historico = s.historico().unwrap();
        assert_eq!(historico.len(), 2);
        let removido = historico[0].id;
        s.remover_historico(removido).unwrap();
        let historico = s.historico().unwrap();
        assert_eq!(historico.len(), 1);
        assert!(historico.iter().all(|h| h.id != removido));

        let versiculos = s.historico_versiculos().unwrap();
        assert_eq!(versiculos.len(), 2);
        let removido_versiculo = versiculos[0].id;
        s.remover_historico_versiculo(removido_versiculo).unwrap();
        let versiculos = s.historico_versiculos().unwrap();
        assert_eq!(versiculos.len(), 1);
        assert!(versiculos.iter().all(|v| v.id != removido_versiculo));

        s.limpar_historico().unwrap();
        assert!(s.historico().unwrap().is_empty());
        assert!(s.historico_versiculos().unwrap().is_empty());
        // Favoritos e anotações não são apagados.
        assert_eq!(s.favoritos().unwrap().len(), 1);
        assert_eq!(s.anotacoes().unwrap().len(), 1);
    }

    #[test]
    fn exportar_capitulo_em_pdf() {
        let s = servico();
        let caminho = caminho_temp("capitulo.pdf");
        s.exportar_capitulo_pdf(1, 1, &caminho).unwrap();

        let bytes = std::fs::read(&caminho).unwrap();
        assert!(bytes.starts_with(b"%PDF"), "cabeçalho PDF ausente");
        assert!(bytes.ends_with(b"%%EOF\n"));
        let conteudo = String::from_utf8_lossy(&bytes);
        assert!(conteudo.contains("No princ"), "texto do capítulo ausente");
        remover_temp(&caminho);
    }
}
