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

use chrono::{Datelike, Local, NaiveDate};
use rusqlite::{params, Connection, OptionalExtension};
use serde_json::{json, Value};

/// Reexportado para quem usa `crate::data::service::EstadoImportacao`.
pub use crate::data::models::EstadoImportacao;
use crate::data::models::{
    Anotacao, BibliaError, Configuracoes, CorFiltro, EscopoBusca, Estatisticas, FamiliaFonte,
    Favorito, Historico, HistoricoVersiculo, ImportacaoOpcoes, Livro, MarcadorTrecho, ModoBusca,
    OrdenarFavoritos, Paginacao, PlanoDia, PlanoItem, PlanoLeitura, Progresso, ReferenciaCruzada,
    Result, ResultadoBusca, ResultadoPagina, TamanhoFonte, Tema, Testamento, TraducaoImportada,
    Versiculo, VERSAO_BIBLIA_PADRAO, VERSAO_EXPORTACAO, VERSAO_SCHEMA,
};
use crate::data::seed::{self, CapituloSeed, VersiculoSeed};
use crate::util::normalizar;

/// Teto do arquivo de importação (#159): acima disso, o JSON é recusado
/// antes de ser lido para a memória (exportações reais têm poucos MB).
pub const LIMITE_IMPORTACAO_BYTES: u64 = 100 * 1024 * 1024;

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
CREATE TABLE IF NOT EXISTS schema_migrations (
    nome TEXT PRIMARY KEY,
    aplicada_em DATETIME DEFAULT CURRENT_TIMESTAMP
);
"#;

/// Migração nomeada aplicada após o schema base e registrada em
/// `schema_migrations`. Idempotente (`CREATE ... IF NOT EXISTS`).
struct Migracao {
    nome: &'static str,
    sql: &'static str,
}

/// Migração `referencias_cruzadas` (#57): tabela de referências cruzadas
/// entre versículos + índices. `votos` ordena por relevância.
const MIGRACOES: &[Migracao] = &[Migracao {
    nome: "referencias_cruzadas",
    sql: r#"
CREATE TABLE IF NOT EXISTS referencias_cruzadas (
    id INTEGER PRIMARY KEY,
    versiculo_id INTEGER NOT NULL REFERENCES versiculos(id),
    referencia_versiculo_id INTEGER NOT NULL REFERENCES versiculos(id),
    votos INTEGER NOT NULL DEFAULT 0,
    UNIQUE(versiculo_id, referencia_versiculo_id),
    CHECK(versiculo_id <> referencia_versiculo_id)
);
CREATE INDEX IF NOT EXISTS idx_referencias_cruzadas_versiculo
    ON referencias_cruzadas(versiculo_id);
CREATE INDEX IF NOT EXISTS idx_referencias_cruzadas_referencia
    ON referencias_cruzadas(referencia_versiculo_id);
"#,
}];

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
    (crate::data::models::chaves_config::TEMA, "claro"),
    (crate::data::models::chaves_config::TAMANHO_FONTE, "media"),
    (crate::data::models::chaves_config::FAMILIA_FONTE, "serif"),
    (crate::data::models::chaves_config::MOSTRAR_NUMEROS, "true"),
    (
        crate::data::models::chaves_config::VERSAO_BIBLIA,
        "King James em Português",
    ),
    (
        crate::data::models::chaves_config::BACKUP_AUTOMATICO,
        "true",
    ),
    (
        crate::data::models::chaves_config::NOTIFICACAO_VERSICULO_DIA,
        "true",
    ),
    (
        crate::data::models::chaves_config::NOTIFICACAO_PLANO,
        "true",
    ),
    (
        crate::data::models::chaves_config::FORMATO_EXPORTACAO,
        "json",
    ),
    (crate::data::models::chaves_config::REDUCE_MOTION, "false"),
    (crate::data::models::chaves_config::ESCALA_GLOBAL, "1.0"),
    (crate::data::models::chaves_config::BUSCA_LIMITE, "50"),
    (
        crate::data::models::chaves_config::BUSCA_ESCOPO,
        "versiculos",
    ),
    (
        crate::data::models::chaves_config::ATALHO_PROXIMO_CAPITULO,
        "Right",
    ),
    (
        crate::data::models::chaves_config::ATALHO_CAPITULO_ANTERIOR,
        "Left",
    ),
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
        let servico =
            Self::inicializar(Connection::open(caminho)?, true).map(|(servico, _)| servico)?;
        restringir_permissoes_banco(caminho);
        Ok(servico)
    }

    /// Variante de [`Self::abrir_com_progresso`] com caminho explícito.
    pub fn abrir_path_com_progresso(caminho: &Path) -> Result<(Self, EstadoImportacao)> {
        let (servico, estado) = Self::inicializar(Connection::open(caminho)?, false)?;
        restringir_permissoes_banco(caminho);
        Ok((servico, estado))
    }

    /// Banco em memória, com o mesmo schema/seed; usado pelos testes.
    pub fn open_in_memory() -> Result<Self> {
        Self::inicializar(Connection::open_in_memory()?, true).map(|(servico, _)| servico)
    }

    /// Banco em memória a partir de um template semeado uma única vez (#129).
    ///
    /// A suíte reimportava os 31.102 versículos por teste (~10 min). Aqui a
    /// semeadura acontece uma vez num arquivo em `temp_dir` (`OnceLock`) e
    /// cada teste recebe uma cópia via backup API do SQLite; `inicializar`
    /// roda sobre a cópia populada (migrações/FTS idempotentes, sem
    /// reimportar nada).
    #[cfg(test)]
    pub(crate) fn open_in_memory_from_template() -> Result<Self> {
        use std::sync::OnceLock;
        static TEMPLATE: OnceLock<std::path::PathBuf> = OnceLock::new();
        let caminho = TEMPLATE.get_or_init(|| {
            let caminho = std::env::temp_dir()
                .join(format!("biblia-sagrada-template-{}.db", std::process::id()));
            if !caminho.exists() {
                let servico = Self::open_path(&caminho).expect("semear o template de testes");
                drop(servico);
                // Mescla o WAL no arquivo principal para o backup enxergar tudo.
                if let Ok(conn) = Connection::open(&caminho) {
                    let _ = conn.execute_batch("PRAGMA wal_checkpoint(TRUNCATE);");
                }
            }
            caminho
        });
        let origem = Connection::open(caminho.as_path())?;
        let mut destino = Connection::open_in_memory()?;
        {
            let backup = rusqlite::backup::Backup::new(&origem, &mut destino)?;
            backup.run_to_completion(100, std::time::Duration::from_millis(10), None)?;
        }
        Self::inicializar(destino, true).map(|(servico, _)| servico)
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
        aplicar_migracoes(&conn)?;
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
            semear_referencias_cruzadas(&conn)?;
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
        if !importar {
            // Banco já populado: garante o seed offline de referências cruzadas.
            semear_referencias_cruzadas(&conn)?;
        }

        let versao: i32 = conn.query_row("PRAGMA user_version", [], |r| r.get(0))?;
        if versao < VERSAO_SCHEMA {
            // Migrações aditivas e idempotentes (#58/#59, #90).
            if versao < 2 {
                migrar_v1_para_v2(&conn)?;
            }
            if versao < 3 {
                migrar_v2_para_v3(&conn)?;
            }
            if versao < 4 {
                migrar_v3_para_v4(&conn)?;
            }
            if versao < 5 {
                migrar_v4_para_v5(&conn)?;
            }
            if versao < 6 {
                migrar_v5_para_v6(&conn)?;
            }
            if versao < 7 {
                migrar_v6_para_v7(&conn)?;
            }
            conn.execute_batch(&format!("PRAGMA user_version = {VERSAO_SCHEMA};"))?;
        }
        // Planos embutidos offline (#59): idempotente; precisa de `livros`.
        semear_planos_embutidos(&conn)?;
        // #96: índice FTS das anotações (idempotente; só com FTS5 disponível).
        if fts {
            garantir_fts_anotacoes(&conn)?;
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
        // Referências cruzadas (#57): semeia após todos os versículos existirem.
        semear_referencias_cruzadas(&self.conn)?;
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
        // #191: se a tradução selecionada (`versao_biblia`) é um pacote
        // importado, o texto vem dele; os `id`s continuam os da tradução
        // embutida (favoritos/anotações apontam para eles).
        if let Some(traducao_id) = self.traducao_selecionada_id()? {
            let mut stmt = self.conn.prepare(
                "SELECT v.id, v.livro_id, v.capitulo, v.numero, t.texto \
                 FROM versiculos v \
                 JOIN versiculos_traducao t \
                   ON t.traducao_id = ?3 AND t.livro_id = v.livro_id \
                  AND t.capitulo = v.capitulo AND t.numero = v.numero \
                 WHERE v.livro_id = ?1 AND v.capitulo = ?2 ORDER BY v.numero",
            )?;
            let linhas = stmt.query_map(params![livro_id, capitulo, traducao_id], |r| {
                Ok(versiculo_de(r, 0))
            })?;
            return Ok(linhas.collect::<std::result::Result<Vec<_>, _>>()?);
        }
        let mut stmt = self.conn.prepare(
            "SELECT id, livro_id, capitulo, numero, texto FROM versiculos \
             WHERE livro_id = ?1 AND capitulo = ?2 ORDER BY numero",
        )?;
        let linhas = stmt.query_map(params![livro_id, capitulo], |r| Ok(versiculo_de(r, 0)))?;
        Ok(linhas.collect::<std::result::Result<Vec<_>, _>>()?)
    }

    /// Id da tradução importada nomeada em `versao_biblia`, se houver (#191).
    fn traducao_selecionada_id(&self) -> Result<Option<i64>> {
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

    pub fn favoritos(&self) -> Result<Vec<Favorito>> {
        self.favoritos_filtrados(CorFiltro::Qualquer, None, OrdenarFavoritos::Recente)
    }

    /// Favoritos com filtro por cor/tag e ordenação (issue #58).
    ///
    /// `cor`: `Qualquer` sem filtro, `SemCor` só binários, `Cor(c)` cor exata.
    /// `tag`: nome da tag (case-insensitive); `None` sem filtro de tag.
    pub fn favoritos_filtrados(
        &self,
        cor: CorFiltro,
        tag: Option<&str>,
        ordem: OrdenarFavoritos,
    ) -> Result<Vec<Favorito>> {
        let mut condicoes = String::new();
        let mut args: Vec<rusqlite::types::Value> = Vec::new();
        match &cor {
            CorFiltro::Qualquer => {}
            CorFiltro::SemCor => condicoes.push_str(" AND f.cor IS NULL"),
            CorFiltro::Cor(c) => {
                condicoes.push_str(" AND f.cor = ?");
                args.push(rusqlite::types::Value::Text(c.clone()));
            }
        }
        if let Some(tag) = tag {
            condicoes.push_str(
                " AND EXISTS (SELECT 1 FROM favorito_tags ft                  JOIN tags t ON t.id = ft.tag_id                  WHERE ft.favorito_id = f.id AND t.nome = ? COLLATE NOCASE)",
            );
            args.push(rusqlite::types::Value::Text(tag.trim().to_string()));
        }
        self.consultar_favoritos(&condicoes, ordem_sql_favoritos(ordem), args)
    }

    /// Favoritos por cor: `Some(cor)` cor exata, `None` só sem cor. (#58)
    pub fn favoritos_por_cor(&self, cor: Option<&str>) -> Result<Vec<Favorito>> {
        let filtro = match cor {
            Some(c) => CorFiltro::Cor(c.to_string()),
            None => CorFiltro::SemCor,
        };
        self.favoritos_filtrados(filtro, None, OrdenarFavoritos::Recente)
    }

    /// Favoritos com uma tag (case-insensitive). (#58)
    pub fn favoritos_por_tag(&self, tag: &str) -> Result<Vec<Favorito>> {
        self.favoritos_filtrados(CorFiltro::Qualquer, Some(tag), OrdenarFavoritos::Recente)
    }

    fn consultar_favoritos(
        &self,
        condicoes: &str,
        ordem_sql: &str,
        args: Vec<rusqlite::types::Value>,
    ) -> Result<Vec<Favorito>> {
        let sql = format!(
            "SELECT f.id, f.versiculo_id, f.criado_em, l.nome, l.abreviacao, \
             v.capitulo, v.numero, v.texto, l.testamento, f.cor \
             FROM favoritos f \
             JOIN versiculos v ON f.versiculo_id = v.id \
             JOIN livros l ON v.livro_id = l.id \
             WHERE 1=1 {condicoes} ORDER BY {ordem_sql}"
        );
        // Coleta as linhas base antes de anexar tags (libera o `stmt`).
        let base: Vec<Favorito> = {
            let mut stmt = self.conn.prepare(&sql)?;
            let linhas = stmt.query_map(rusqlite::params_from_iter(args), |r| {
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
                    cor: r.get(9)?,
                    tags: Vec::new(),
                })
            })?;
            linhas.collect::<std::result::Result<Vec<_>, _>>()?
        };
        let mut out = Vec::with_capacity(base.len());
        for mut f in base {
            f.tags = self.tags_do_favorito(f.id)?;
            out.push(f);
        }
        Ok(out)
    }

    /// Tags de um favorito (pelo id da tabela `favoritos`), ordem alfabética.
    fn tags_do_favorito(&self, favorito_id: i64) -> Result<Vec<String>> {
        let mut stmt = self.conn.prepare(
            "SELECT t.nome FROM favorito_tags ft \
             JOIN tags t ON t.id = ft.tag_id \
             WHERE ft.favorito_id = ?1 ORDER BY t.nome",
        )?;
        let linhas = stmt.query_map(params![favorito_id], |r| r.get::<_, String>(0))?;
        Ok(linhas.collect::<std::result::Result<Vec<_>, _>>()?)
    }

    /// id da tabela `favoritos` para um versículo favoritado.
    fn favorito_id_por_versiculo(&self, versiculo_id: i64) -> Result<Option<i64>> {
        let id: Option<i64> = self
            .conn
            .query_row(
                "SELECT id FROM favoritos WHERE versiculo_id = ?1",
                params![versiculo_id],
                |r| r.get(0),
            )
            .optional()?;
        Ok(id)
    }

    /// Define a cor de um favorito (issue #58). `None`/vazio = sem cor
    /// (favorito binário). Sem efeito se o versículo não é favorito.
    pub fn definir_cor_favorito(&self, versiculo_id: i64, cor: Option<&str>) -> Result<()> {
        let cor = cor.map(str::trim).filter(|c| !c.is_empty());
        self.conn.execute(
            "UPDATE favoritos SET cor = ?1 WHERE versiculo_id = ?2",
            params![cor, versiculo_id],
        )?;
        Ok(())
    }

    /// Cor atual de um favorito; `None` se sem cor ou não favoritado.
    pub fn cor_favorito(&self, versiculo_id: i64) -> Result<Option<String>> {
        let cor: Option<Option<String>> = self
            .conn
            .query_row(
                "SELECT cor FROM favoritos WHERE versiculo_id = ?1",
                params![versiculo_id],
                |r| r.get(0),
            )
            .optional()?;
        Ok(cor.flatten())
    }

    /// Cria um marcador por trecho (#108), validando o intervalo contra o
    /// capítulo. Devolve o id criado.
    pub fn criar_marcador_trecho(
        &self,
        livro_id: i64,
        capitulo: i32,
        versiculo_inicio: i32,
        versiculo_fim: i32,
        cor: Option<&str>,
        nota: &str,
    ) -> Result<i64> {
        if capitulo < 1 || versiculo_inicio < 1 || versiculo_fim < versiculo_inicio {
            return Err(BibliaError::Outro(format!(
                "intervalo inválido: versículos {versiculo_inicio}–{versiculo_fim} do capítulo {capitulo}"
            )));
        }
        let total: i64 = self.conn.query_row(
            "SELECT COUNT(*) FROM versiculos WHERE livro_id = ?1 AND capitulo = ?2",
            params![livro_id, capitulo],
            |r| r.get(0),
        )?;
        if total == 0 {
            return Err(BibliaError::Outro(format!(
                "livro {livro_id}, capítulo {capitulo}: nenhum versículo encontrado"
            )));
        }
        if versiculo_fim as i64 > total {
            return Err(BibliaError::Outro(format!(
                "versículo {versiculo_fim} além do fim do capítulo {capitulo} ({total} versículos)"
            )));
        }
        let cor = cor.map(str::trim).filter(|c| !c.is_empty());
        self.conn.execute(
            "INSERT INTO marcadores_trecho \
             (livro_id, capitulo, versiculo_inicio, versiculo_fim, cor, nota) \
             VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
            params![
                livro_id,
                capitulo,
                versiculo_inicio,
                versiculo_fim,
                cor,
                nota.trim()
            ],
        )?;
        Ok(self.conn.last_insert_rowid())
    }

    /// Marcadores por trecho de um capítulo (#108), por posição.
    pub fn marcadores_trecho_capitulo(
        &self,
        livro_id: i64,
        capitulo: i32,
    ) -> Result<Vec<MarcadorTrecho>> {
        self.marcadores_trecho_query(Some((livro_id, capitulo)))
    }

    /// Todos os marcadores por trecho (#108), para exportação.
    pub fn marcadores_trecho_todos(&self) -> Result<Vec<MarcadorTrecho>> {
        self.marcadores_trecho_query(None)
    }

    fn marcadores_trecho_query(&self, filtro: Option<(i64, i32)>) -> Result<Vec<MarcadorTrecho>> {
        let sql = "SELECT m.id, m.livro_id, l.nome, l.abreviacao, m.capitulo, \
                   m.versiculo_inicio, m.versiculo_fim, m.cor, m.nota, m.criado_em \
                   FROM marcadores_trecho m                    JOIN livros l ON l.id = m.livro_id";
        let (sql, ordenacao) = match filtro {
            Some(_) => (
                format!("{sql} WHERE m.livro_id = ?1 AND m.capitulo = ?2"),
                " ORDER BY m.versiculo_inicio, m.id",
            ),
            None => (
                sql.to_string(),
                " ORDER BY m.livro_id, m.capitulo, m.versiculo_inicio, m.id",
            ),
        };
        let sql = format!("{sql}{ordenacao}");
        let montar = |r: &rusqlite::Row<'_>| -> rusqlite::Result<MarcadorTrecho> {
            Ok(MarcadorTrecho {
                id: r.get(0)?,
                livro_id: r.get(1)?,
                livro_nome: r.get(2)?,
                abreviacao: r.get(3)?,
                capitulo: r.get(4)?,
                versiculo_inicio: r.get(5)?,
                versiculo_fim: r.get(6)?,
                cor: r.get(7)?,
                nota: r.get(8)?,
                criado_em: r.get(9)?,
            })
        };
        let mut stmt = self.conn.prepare(&sql)?;
        let linhas: Vec<MarcadorTrecho> = match filtro {
            Some((livro_id, capitulo)) => stmt
                .query_map(params![livro_id, capitulo], montar)?
                .collect::<std::result::Result<Vec<_>, _>>()?,
            None => stmt
                .query_map([], montar)?
                .collect::<std::result::Result<Vec<_>, _>>()?,
        };
        Ok(linhas)
    }

    /// Remove um marcador por trecho (#108).
    pub fn remover_marcador_trecho(&self, marcador_id: i64) -> Result<()> {
        let removidos = self.conn.execute(
            "DELETE FROM marcadores_trecho WHERE id = ?1",
            params![marcador_id],
        )?;
        if removidos == 0 {
            return Err(BibliaError::Outro(format!(
                "marcador por trecho {marcador_id} não existe"
            )));
        }
        Ok(())
    }

    /// Lista todas as tags conhecidas, ordem alfabética. (#58)
    pub fn tags(&self) -> Result<Vec<String>> {
        let mut stmt = self.conn.prepare("SELECT nome FROM tags ORDER BY nome")?;
        let linhas = stmt.query_map([], |r| r.get::<_, String>(0))?;
        Ok(linhas.collect::<std::result::Result<Vec<_>, _>>()?)
    }

    /// Tags de um favorito (por `versiculo_id`), ordem alfabética. (#58)
    pub fn tags_favorito(&self, versiculo_id: i64) -> Result<Vec<String>> {
        match self.favorito_id_por_versiculo(versiculo_id)? {
            Some(favorito_id) => self.tags_do_favorito(favorito_id),
            None => Ok(Vec::new()),
        }
    }

    /// Adiciona uma tag a um favorito (cria a tag se necessário). (#58)
    ///
    /// Erro se o versículo não é favorito. Tag vazia é ignorada.
    pub fn adicionar_tag_favorito(&self, versiculo_id: i64, tag: &str) -> Result<()> {
        let tag = tag.trim();
        if tag.is_empty() {
            return Ok(());
        }
        let favorito_id = self
            .favorito_id_por_versiculo(versiculo_id)?
            .ok_or_else(|| {
                BibliaError::Outro(format!("versículo {versiculo_id} não é favorito"))
            })?;
        self.conn.execute(
            "INSERT OR IGNORE INTO tags (nome) VALUES (?1)",
            params![tag],
        )?;
        let tag_id: i64 = self.conn.query_row(
            "SELECT id FROM tags WHERE nome = ?1 COLLATE NOCASE",
            params![tag],
            |r| r.get(0),
        )?;
        self.conn.execute(
            "INSERT OR IGNORE INTO favorito_tags (favorito_id, tag_id) VALUES (?1, ?2)",
            params![favorito_id, tag_id],
        )?;
        Ok(())
    }

    /// Remove uma tag de um favorito; a tag permanece no catálogo. (#58)
    pub fn remover_tag_favorito(&self, versiculo_id: i64, tag: &str) -> Result<()> {
        let tag = tag.trim();
        if let Some(favorito_id) = self.favorito_id_por_versiculo(versiculo_id)? {
            self.conn.execute(
                "DELETE FROM favorito_tags WHERE favorito_id = ?1 \
                 AND tag_id = (SELECT id FROM tags WHERE nome = ?2 COLLATE NOCASE)",
                params![favorito_id, tag],
            )?;
        }
        Ok(())
    }

    /// Tags de uma anotação, ordem alfabética (#103).
    pub fn tags_da_anotacao(&self, anotacao_id: i64) -> Result<Vec<String>> {
        let mut stmt = self.conn.prepare(
            "SELECT t.nome FROM anotacao_tags at              JOIN tags t ON t.id = at.tag_id              WHERE at.anotacao_id = ?1 ORDER BY t.nome",
        )?;
        let linhas = stmt.query_map(params![anotacao_id], |r| r.get::<_, String>(0))?;
        Ok(linhas.collect::<std::result::Result<Vec<_>, _>>()?)
    }

    /// Adiciona uma tag a uma anotação (cria a tag se necessário, #103).
    pub fn adicionar_tag_anotacao(&self, anotacao_id: i64, tag: &str) -> Result<()> {
        let tag = tag.trim();
        if tag.is_empty() {
            return Ok(());
        }
        let existe: bool = self.conn.query_row(
            "SELECT EXISTS(SELECT 1 FROM anotacoes WHERE id = ?1)",
            params![anotacao_id],
            |r| r.get(0),
        )?;
        if !existe {
            return Err(BibliaError::Outro(format!(
                "anotação {anotacao_id} não existe"
            )));
        }
        self.conn.execute(
            "INSERT OR IGNORE INTO tags (nome) VALUES (?1)",
            params![tag],
        )?;
        self.conn.execute(
            "INSERT OR IGNORE INTO anotacao_tags (anotacao_id, tag_id)              SELECT ?1, id FROM tags WHERE nome = ?2 COLLATE NOCASE",
            params![anotacao_id, tag],
        )?;
        Ok(())
    }

    /// Remove uma tag de uma anotação; a tag permanece no catálogo (#103).
    pub fn remover_tag_anotacao(&self, anotacao_id: i64, tag: &str) -> Result<()> {
        self.conn.execute(
            "DELETE FROM anotacao_tags WHERE anotacao_id = ?1              AND tag_id = (SELECT id FROM tags WHERE nome = ?2 COLLATE NOCASE)",
            params![anotacao_id, tag],
        )?;
        Ok(())
    }

    pub fn is_favorito(&self, versiculo_id: i64) -> Result<bool> {
        let existe: i64 = self.conn.query_row(
            "SELECT EXISTS(SELECT 1 FROM favoritos WHERE versiculo_id = ?1)",
            params![versiculo_id],
            |r| r.get(0),
        )?;
        Ok(existe != 0)
    }

    /// Referências cruzadas de um versículo (#57).
    ///
    /// Devolve os versículos alvo relacionados, com livro/referência/texto
    /// resolvidos para exibição e navegação. Ordena por relevância
    /// (`votos DESC`) e depois ordem canônica (`livro.ordem, capitulo, numero`).
    /// Versículo inexistente ou sem referências devolve lista vazia.
    pub fn referencias_cruzadas(&self, versiculo_id: i64) -> Result<Vec<ReferenciaCruzada>> {
        let mut stmt = self.conn.prepare(
            "SELECT rc.id, rc.versiculo_id, rc.referencia_versiculo_id, rc.votos, \
             v.livro_id, l.nome, l.abreviacao, v.capitulo, v.numero, v.texto, l.testamento \
             FROM referencias_cruzadas rc \
             JOIN versiculos v ON v.id = rc.referencia_versiculo_id \
             JOIN livros l ON l.id = v.livro_id \
             WHERE rc.versiculo_id = ?1 \
             ORDER BY rc.votos DESC, l.ordem, v.capitulo, v.numero",
        )?;
        let linhas = stmt.query_map(params![versiculo_id], |r| {
            Ok(ReferenciaCruzada {
                id: r.get(0)?,
                versiculo_id: r.get(1)?,
                referencia_versiculo_id: r.get(2)?,
                votos: r.get(3)?,
                livro_id: r.get(4)?,
                livro_nome: r.get(5)?,
                abreviacao: r.get(6)?,
                capitulo: r.get(7)?,
                versiculo_numero: r.get(8)?,
                texto: r.get(9)?,
                testamento: parse_testamento(&r.get::<_, String>(10)?),
            })
        })?;
        Ok(linhas.collect::<std::result::Result<Vec<_>, _>>()?)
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

    // ------------------------------------------------------------------
    // Planos de leitura (issue #59)
    // ------------------------------------------------------------------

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
    fn estado_calendario_plano(&self, plano_id: i64) -> Result<(bool, Option<String>, bool)> {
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

    /// `marcar_concluido` (issue #59): marca/desmarca um item do dia.
    ///
    /// Erro se o plano ou o item `(dia,livro_id,capitulo)` não existe.
    /// `concluido=false` remove o registro.
    pub fn marcar_concluido(
        &self,
        plano_id: i64,
        dia: i32,
        livro_id: i64,
        capitulo: i32,
        concluido: bool,
    ) -> Result<()> {
        let existe_item: bool = self.conn.query_row(
            "SELECT EXISTS(SELECT 1 FROM plano_itens WHERE plano_id = ?1 AND dia = ?2 \
             AND livro_id = ?3 AND capitulo = ?4)",
            params![plano_id, dia, livro_id, capitulo],
            |r| r.get(0),
        )?;
        if !existe_item {
            return Err(BibliaError::Outro(format!(
                "item não encontrado no plano {plano_id}: dia {dia}, livro {livro_id}, capítulo {capitulo}"
            )));
        }
        if concluido {
            self.conn.execute(
                "INSERT OR REPLACE INTO plano_progresso \
                 (plano_id, dia, livro_id, capitulo, concluido_em) \
                 VALUES (?1, ?2, ?3, ?4, ?5)",
                params![plano_id, dia, livro_id, capitulo, agora_iso_local()],
            )?;
            // #90: concluir no plano também marca o capítulo como lido.
            self.conn.execute(
                "INSERT OR IGNORE INTO capitulos_lidos (livro_id, capitulo) VALUES (?1, ?2)",
                params![livro_id, capitulo],
            )?;
        } else {
            self.conn.execute(
                "DELETE FROM plano_progresso WHERE plano_id = ?1 AND dia = ?2 \
                 AND livro_id = ?3 AND capitulo = ?4",
                params![plano_id, dia, livro_id, capitulo],
            )?;
            // #90: só desmarca o capítulo se não restar progresso dele em outro plano.
            let restantes: i64 = self.conn.query_row(
                "SELECT COUNT(*) FROM plano_progresso WHERE livro_id = ?1 AND capitulo = ?2",
                params![livro_id, capitulo],
                |r| r.get(0),
            )?;
            if restantes == 0 {
                self.conn.execute(
                    "DELETE FROM capitulos_lidos WHERE livro_id = ?1 AND capitulo = ?2",
                    params![livro_id, capitulo],
                )?;
            }
        }
        Ok(())
    }

    /// Capítulos já lidos de um livro (#178: indicador no seletor de livros).
    pub fn capitulos_lidos_do_livro(
        &self,
        livro_id: i64,
    ) -> Result<std::collections::HashSet<i32>> {
        let mut stmt = self.conn.prepare(
            "SELECT capitulo FROM capitulos_lidos WHERE livro_id = ?1 ORDER BY capitulo",
        )?;
        let linhas = stmt.query_map(params![livro_id], |r| r.get::<_, i32>(0))?;
        let mut lidos = std::collections::HashSet::new();
        for linha in linhas {
            lidos.insert(linha?);
        }
        Ok(lidos)
    }

    /// `true` se o capítulo foi marcado como lido (#90).
    pub fn capitulo_lido(&self, livro_id: i64, capitulo: i32) -> Result<bool> {
        let existe: i64 = self.conn.query_row(
            "SELECT EXISTS(SELECT 1 FROM capitulos_lidos WHERE livro_id = ?1 AND capitulo = ?2)",
            params![livro_id, capitulo],
            |r| r.get(0),
        )?;
        Ok(existe != 0)
    }

    /// Marca/desmarca um capítulo como lido e sincroniza o progresso dos planos (#90).
    ///
    /// Marcar conclui todos os itens de plano do capítulo; desmarcar remove
    /// esses itens. Retorna quantos itens de plano foram alterados.
    pub fn marcar_capitulo_lido(&self, livro_id: i64, capitulo: i32, lido: bool) -> Result<usize> {
        let tx = self.conn.unchecked_transaction()?;
        let alterados = if lido {
            tx.execute(
                "INSERT OR IGNORE INTO capitulos_lidos (livro_id, capitulo) VALUES (?1, ?2)",
                params![livro_id, capitulo],
            )?;
            tx.execute(
                "INSERT OR IGNORE INTO plano_progresso                  (plano_id, dia, livro_id, capitulo, concluido_em)                  SELECT plano_id, dia, livro_id, capitulo, ?3 FROM plano_itens                  WHERE livro_id = ?1 AND capitulo = ?2",
                params![livro_id, capitulo, agora_iso_local()],
            )?
        } else {
            tx.execute(
                "DELETE FROM capitulos_lidos WHERE livro_id = ?1 AND capitulo = ?2",
                params![livro_id, capitulo],
            )?;
            tx.execute(
                "DELETE FROM plano_progresso WHERE livro_id = ?1 AND capitulo = ?2",
                params![livro_id, capitulo],
            )?
        };
        tx.commit()?;
        Ok(alterados)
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
        let mut out = linhas.collect::<std::result::Result<Vec<_>, _>>()?;
        for a in &mut out {
            a.tags = self.tags_da_anotacao(a.id)?;
        }
        Ok(out)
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
        let mut out = linhas.collect::<std::result::Result<Vec<_>, _>>()?;
        for a in &mut out {
            a.tags = self.tags_da_anotacao(a.id)?;
        }
        Ok(out)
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
    ///
    /// Limpa o cache `ultimo_registrado` apenas quando a linha removida
    /// apontava para o versículo registrado por último (#50).
    pub fn remover_historico_versiculo(&self, id: i64) -> Result<()> {
        let tx = self.conn.unchecked_transaction()?;
        let versiculo_id_removido: Option<i64> = tx
            .query_row(
                "SELECT versiculo_id FROM historico_versiculos WHERE id = ?1",
                params![id],
                |r| r.get(0),
            )
            .optional()?;
        tx.execute(
            "DELETE FROM historico_versiculos WHERE id = ?1",
            params![id],
        )?;
        tx.commit()?;
        if let Some(versiculo_id_removido) = versiculo_id_removido {
            if self.ultimo_registrado.get() == Some(versiculo_id_removido) {
                self.ultimo_registrado.set(None);
            }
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

    /// Registra `segundos` de leitura no dia de hoje (#155, schema v6).
    /// Chamadas repetidas somam no mesmo dia.
    pub fn registrar_tempo_leitura(&self, segundos: u64) -> Result<()> {
        if segundos == 0 {
            return Ok(());
        }
        self.conn.execute(
            "INSERT INTO tempo_leitura_dia (dia, segundos) VALUES (?1, ?2) \
             ON CONFLICT(dia) DO UPDATE SET segundos = segundos + ?2",
            params![hoje_iso(), segundos as i64],
        )?;
        Ok(())
    }

    /// Tempo de leitura por dia no intervalo `[inicio, fim]` (ISO), em ordem (#155).
    pub fn tempo_leitura_entre(&self, inicio: &str, fim: &str) -> Result<Vec<(String, u64)>> {
        let mut stmt = self
            .conn
            .prepare("SELECT dia, segundos FROM tempo_leitura_dia WHERE dia >= ?1 AND dia <= ?2 ORDER BY dia")?;
        let linhas = stmt.query_map(params![inicio, fim], |r| {
            Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)? as u64))
        })?;
        Ok(linhas.collect::<std::result::Result<Vec<_>, _>>()?)
    }

    /// Apaga todo o tempo de leitura registrado (#180, privacidade).
    ///
    /// Quem chama invalida o cache da tela Início (cartão semanal).
    pub fn descartar_tempo_leitura(&self) -> Result<()> {
        self.conn.execute("DELETE FROM tempo_leitura_dia", [])?;
        Ok(())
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
        if let Some(v) = valores.get(crate::data::models::chaves_config::TEMA) {
            cfg.tema = parse_tema(v);
        }
        if let Some(v) = valores.get(crate::data::models::chaves_config::TAMANHO_FONTE) {
            cfg.tamanho_fonte = parse_tamanho(v);
        }
        if let Some(v) = valores
            .get(crate::data::models::chaves_config::FAMILIA_FONTE)
            .or_else(|| valores.get(crate::data::models::chaves_config::LEGADO_FAMILIA))
        {
            cfg.familia_fonte = parse_familia(v);
        }
        if let Some(v) = valores
            .get(crate::data::models::chaves_config::MOSTRAR_NUMEROS)
            .or_else(|| valores.get(crate::data::models::chaves_config::LEGADO_MOSTRAR_NUMEROS))
        {
            cfg.mostrar_numeros = v.trim().eq_ignore_ascii_case("true") || v.trim() == "1";
        }
        if let Some(v) = valores.get(crate::data::models::chaves_config::REDUCE_MOTION) {
            cfg.reduce_motion = v.trim().eq_ignore_ascii_case("true") || v.trim() == "1";
        }
        if let Some(v) = valores.get(crate::data::models::chaves_config::BUSCA_LIMITE) {
            cfg.busca_limite = v
                .parse::<u32>()
                .unwrap_or(50)
                .min(crate::data::models::LIMITE_BUSCA_MAXIMO);
        }
        if let Some(v) = valores.get(crate::data::models::chaves_config::BUSCA_ESCOPO) {
            cfg.busca_escopo = v.clone();
        }
        if let Some(v) = valores.get(crate::data::models::chaves_config::ATALHO_PROXIMO_CAPITULO) {
            cfg.atalho_proximo_capitulo = v.clone();
        }
        if let Some(v) = valores.get(crate::data::models::chaves_config::ATALHO_CAPITULO_ANTERIOR) {
            cfg.atalho_capitulo_anterior = v.clone();
        }
        if let Some(v) = valores.get(crate::data::models::chaves_config::ESCALA_GLOBAL) {
            if let Ok(escala) = v.trim().parse::<f32>() {
                cfg.escala_global = escala.clamp(0.5, 3.0);
            }
        }
        if let Some(v) = valores.get(crate::data::models::chaves_config::VERSAO_BIBLIA) {
            cfg.versao_biblia = v.clone();
        }
        if let Some(v) = valores.get(crate::data::models::chaves_config::BACKUP_AUTOMATICO) {
            cfg.backup_automatico = v.trim().eq_ignore_ascii_case("true") || v.trim() == "1";
        }
        if let Some(v) = valores.get(crate::data::models::chaves_config::NOTIFICACAO_PLANO) {
            cfg.notificacao_plano = v == "true";
        }
        if let Some(v) = valores.get(crate::data::models::chaves_config::NOTIFICACAO_VERSICULO_DIA)
        {
            cfg.notificacao_versiculo_dia =
                v.trim().eq_ignore_ascii_case("true") || v.trim() == "1";
        }
        if let Some(v) = valores.get(crate::data::models::chaves_config::FORMATO_EXPORTACAO) {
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
    fn linhas_relatorio(&self) -> Result<Vec<String>> {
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

    /// `PRAGMA wal_checkpoint(TRUNCATE)` explícito (#65/#43).
    ///
    /// Trunca o `-wal` sem alterar `synchronous`. Devolve o `Result` para
    /// chamadores que precisam saber se truncou.
    pub fn checkpoint_wal(&self) -> Result<()> {
        checkpoint_wal(&self.conn)
    }
}

/// Encerramento best-effort (#65): trunca o `-wal` ao soltar o serviço, sem
/// propagar erros (nada resta a fazer num `drop`). Bancos em memória e conexões
/// somente-leitura ignoram silenciosamente.
impl Drop for SqliteBibliaService {
    fn drop(&mut self) {
        let _ = checkpoint_wal(&self.conn);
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

/// Aplica migrações nomeadas pendentes (#57 `referencias_cruzadas`, ...).
fn aplicar_migracoes(conn: &Connection) -> Result<()> {
    for migracao in MIGRACOES {
        let aplicada: bool = conn.query_row(
            "SELECT EXISTS(SELECT 1 FROM schema_migrations WHERE nome = ?1)",
            params![migracao.nome],
            |r| r.get(0),
        )?;
        if aplicada {
            continue;
        }
        let tx = conn.unchecked_transaction()?;
        tx.execute_batch(migracao.sql)?;
        tx.execute(
            "INSERT INTO schema_migrations (nome) VALUES (?1)",
            params![migracao.nome],
        )?;
        tx.commit()?;
    }
    Ok(())
}

/// Semeia referências cruzadas **offline** (#57) quando a tabela está vazia e
/// há versículos. Nunca apaga dados existentes. `INSERT OR IGNORE` + `JOIN`
/// garante integridade referencial e ignora triplas sem versículo correspondente.
fn semear_referencias_cruzadas(conn: &Connection) -> Result<()> {
    let ja_tem: i64 = conn.query_row("SELECT COUNT(*) FROM referencias_cruzadas", [], |r| {
        r.get(0)
    })?;
    if ja_tem > 0 {
        return Ok(());
    }
    let total_versiculos: i64 =
        conn.query_row("SELECT COUNT(*) FROM versiculos", [], |r| r.get(0))?;
    if total_versiculos == 0 {
        return Ok(());
    }
    let seed = seed::referencias_cruzadas()?;
    let tx = conn.unchecked_transaction()?;
    {
        let mut stmt = tx.prepare(
            "INSERT OR IGNORE INTO referencias_cruzadas \
                 (versiculo_id, referencia_versiculo_id, votos) \
             SELECT v1.id, v2.id, ?7 FROM versiculos v1 \
             JOIN versiculos v2 \
               ON v2.livro_id = ?4 AND v2.capitulo = ?5 AND v2.numero = ?6 \
             WHERE v1.livro_id = ?1 AND v1.capitulo = ?2 AND v1.numero = ?3 \
               AND v1.id <> v2.id",
        )?;
        for r in &seed {
            stmt.execute(params![
                r.de.0, r.de.1, r.de.2, r.para.0, r.para.1, r.para.2, r.votos
            ])?;
        }
    }
    tx.commit()?;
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
        tags: Vec::new(),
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
        "vidro" | "vidro_liquido" | "liquid_glass" | "glass" => Tema::Vidro,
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
        Tema::Vidro => "vidro",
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
    let modo = if exata {
        ModoBusca::FraseExata
    } else {
        ModoBusca::TodasAsPalavras
    };
    consulta_fts_modo(termo, modo, 5)
}

fn consulta_fts_modo(termo: &str, modo: ModoBusca, distancia: u32) -> Option<String> {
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
    match modo {
        ModoBusca::TodasAsPalavras => Some(escapadas.join(" AND ")),
        ModoBusca::FraseExata => Some(format!("\"{}\"", escapadas.join(" "))),
        ModoBusca::PalavrasProximas => Some(format!(
            "NEAR({}, {})",
            escapadas.join(" "),
            distancia.max(1)
        )),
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
        // #129: cópia do template semeado uma vez (não reimporta a Bíblia).
        SqliteBibliaService::open_in_memory_from_template().expect("abrir banco em memória")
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
        assert_eq!(user_version, VERSAO_SCHEMA);
    }

    /// #57: migração `referencias_cruzadas` + seed offline + API + navegação.
    #[test]
    fn referencias_cruzadas_migracao_seed_api_e_navegacao() {
        let s = servico();

        // Migração nomeada aplicada e registrada.
        let migracao_aplicada: bool = s
            .conn
            .query_row(
                "SELECT EXISTS(SELECT 1 FROM schema_migrations WHERE nome = 'referencias_cruzadas')",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert!(migracao_aplicada, "migração referencias_cruzadas ausente");
        let tabela: bool = s
            .conn
            .query_row(
                "SELECT EXISTS(SELECT 1 FROM sqlite_master WHERE type='table' AND name='referencias_cruzadas')",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert!(tabela, "tabela referencias_cruzadas ausente");

        // Seed offline carregado.
        let total_refs: i64 = s
            .conn
            .query_row("SELECT COUNT(*) FROM referencias_cruzadas", [], |r| {
                r.get(0)
            })
            .unwrap();
        assert!(total_refs > 100_000, "seed offline vazio: {total_refs}");

        // Integridade referencial e sem auto-referência.
        let invalidas: i64 = s
            .conn
            .query_row(
                "SELECT COUNT(*) FROM referencias_cruzadas rc \
                 LEFT JOIN versiculos v1 ON v1.id = rc.versiculo_id \
                 LEFT JOIN versiculos v2 ON v2.id = rc.referencia_versiculo_id \
                 WHERE v1.id IS NULL OR v2.id IS NULL OR rc.versiculo_id = rc.referencia_versiculo_id",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(invalidas, 0);

        // Gn 1:1 (id 1) tem referências cruzadas conhecidas.
        let gn11 = s.referencias_cruzadas(1).unwrap();
        assert!(!gn11.is_empty(), "Gn 1:1 sem referências cruzadas");
        // Todo alvo é um versículo real e nunca o próprio versículo.
        for r in &gn11 {
            assert_ne!(r.referencia_versiculo_id, 1);
            assert_eq!(r.versiculo_id, 1);
            assert!(!r.abreviacao.is_empty());
            assert!(!r.texto.is_empty());
            assert!(r.capitulo >= 1 && r.versiculo_numero >= 1);
        }
        // Ordena por votos DESC.
        let votos: Vec<i32> = gn11.iter().map(|r| r.votos).collect();
        let mut ordenado = votos.clone();
        ordenado.sort_unstable_by(|a, b| b.cmp(a));
        assert_eq!(votos, ordenado);

        // Navegar: o alvo resolve para um versículo existente com o mesmo id.
        let alvo = &gn11[0];
        let (v, _nome) = s.versiculo(alvo.referencia_versiculo_id).unwrap().unwrap();
        assert_eq!(v.id, alvo.referencia_versiculo_id);
        assert_eq!(v.livro_id, alvo.livro_id);
        assert_eq!(v.capitulo, alvo.capitulo);
        assert_eq!(v.numero, alvo.versiculo_numero);
        assert_eq!(v.texto, alvo.texto);

        // Versículo inexistente -> vazio, sem erro.
        assert!(s.referencias_cruzadas(99_999_999).unwrap().is_empty());
    }

    /// #57 + #41: importação diferida também semeia referências cruzadas no fim.
    #[test]
    fn referencias_cruzadas_importacao_diferida() {
        let tmp = std::env::temp_dir().join(format!(
            "biblia-refs-defer-{}-{}.db",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let _ = std::fs::remove_file(&tmp);
        let (mut s, _) = SqliteBibliaService::abrir_path_com_progresso(&tmp).unwrap();
        // Antes da importação não há versículos nem referências.
        assert!(s.referencias_cruzadas(1).unwrap().is_empty());
        loop {
            match s.passo_importacao().unwrap() {
                EstadoImportacao::Concluido => break,
                EstadoImportacao::EmAndamento { .. } => {}
            }
        }
        let total: i64 = s
            .conn
            .query_row("SELECT COUNT(*) FROM referencias_cruzadas", [], |r| {
                r.get(0)
            })
            .unwrap();
        assert!(
            total > 100_000,
            "seed não aplicado na importação diferida: {total}"
        );
        assert!(!s.referencias_cruzadas(1).unwrap().is_empty());
        let _ = std::fs::remove_file(&tmp);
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

        s.set_configuracao(crate::data::models::chaves_config::TEMA, "escuro")
            .unwrap();
        s.set_configuracao(crate::data::models::chaves_config::TEMA, "sistema")
            .unwrap();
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
    fn registrar_remover_registrar_versiculo_recria_linha() {
        let s = servico();
        let versiculo_id = 7;

        // registrar: cria linha e marca `ultimo_registrado`
        s.registrar_versiculo(versiculo_id).unwrap();
        assert_eq!(s.historico_versiculos().unwrap().len(), 1);

        // remover a linha do histórico (id da linha != versiculo_id)
        let historico_id: i64 = s
            .conn
            .query_row(
                "SELECT id FROM historico_versiculos WHERE versiculo_id = ?1",
                params![versiculo_id],
                |r| r.get(0),
            )
            .unwrap();
        s.remover_historico_versiculo(historico_id).unwrap();
        assert!(s.historico_versiculos().unwrap().is_empty());

        // registrar de novo: não pode ser ignorado pelo cache `ultimo_registrado` (#50)
        s.registrar_versiculo(versiculo_id).unwrap();
        let hist = s.historico_versiculos().unwrap();
        assert_eq!(hist.len(), 1);
        assert_eq!(hist[0].versiculo_id, versiculo_id);
        let total: i64 = s
            .conn
            .query_row("SELECT COUNT(*) FROM historico_versiculos", [], |r| {
                r.get(0)
            })
            .unwrap();
        assert_eq!(total, 1);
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

    /// #65: `impl Drop` trunca o `-wal` (`wal_checkpoint(TRUNCATE)`).
    #[test]
    fn drop_faz_wal_checkpoint_truncate() {
        let caminho = caminho_temp("drop-wal");
        remover_temp(&caminho);
        {
            let s = SqliteBibliaService::open_path(&caminho).unwrap();
            // Gera trabalho no `-wal` (modo WAL ativo no banco em arquivo).
            s.salvar_anotacao(1, "WAL", "gera entradas no -wal")
                .unwrap();
            s.toggle_favorito(1).unwrap();
            let wal = std::path::PathBuf::from(format!("{}-wal", caminho.display()));
            // antes do drop pode haver `-wal`; o que importa é o estado após `drop`.
            let _ = std::fs::metadata(&wal);
        } // <-- `drop(s)` roda `PRAGMA wal_checkpoint(TRUNCATE)`.

        let wal = std::path::PathBuf::from(format!("{}-wal", caminho.display()));
        let tamanho_wal = std::fs::metadata(&wal).map(|m| m.len()).unwrap_or(0);
        assert!(
            tamanho_wal == 0 || !wal.exists(),
            "após drop, `-wal` deveria estar truncado/ausente, tem {tamanho_wal} bytes"
        );
        remover_temp(&caminho);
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
        origem
            .set_configuracao(crate::data::models::chaves_config::TEMA, "escuro")
            .unwrap();
        origem
            .set_configuracao(crate::data::models::chaves_config::TAMANHO_FONTE, "grande")
            .unwrap();
        origem
            .set_configuracao(crate::data::models::chaves_config::MOSTRAR_NUMEROS, "false")
            .unwrap();
        origem.registrar_historico(1, 2).unwrap();
        origem.registrar_historico(40, 3).unwrap();
        origem.registrar_versiculo(7).unwrap();

        let caminho = caminho_temp("round-trip.json");
        origem.exportar(&caminho).unwrap();
        let conteudo = std::fs::read_to_string(&caminho).unwrap();
        let json: Value = serde_json::from_str(&conteudo).unwrap();
        assert_eq!(json["schema_versao"], VERSAO_EXPORTACAO);
        assert_eq!(json["schema_version"], VERSAO_EXPORTACAO);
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

        std::fs::write(
            &caminho,
            format!(
                r#"{{"schema_versao": {}, "favoritos": []}}"#,
                VERSAO_EXPORTACAO + 1
            ),
        )
        .unwrap();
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

    // ===================== Issue #58: favoritos cor/tags =====================

    #[test]
    fn toggle_favorito_compat_sem_cor() {
        let s = servico();
        assert!(s.toggle_favorito(1).unwrap());
        assert!(s.is_favorito(1).unwrap());
        // Favorito binário: sem cor, sem tags.
        assert_eq!(s.cor_favorito(1).unwrap(), None);
        let f = &s.favoritos().unwrap()[0];
        assert_eq!(f.cor, None);
        assert!(f.tags.is_empty());
        // Remoção intacta.
        assert!(!s.toggle_favorito(1).unwrap());
        assert!(s.favoritos().unwrap().is_empty());
    }

    #[test]
    fn definir_e_limpar_cor_favorito() {
        let s = servico();
        s.toggle_favorito(1).unwrap();
        s.definir_cor_favorito(1, Some("amarelo")).unwrap();
        assert_eq!(s.cor_favorito(1).unwrap().as_deref(), Some("amarelo"));
        // Espaços aparados; vazio => sem cor.
        s.definir_cor_favorito(1, Some("  verde ")).unwrap();
        assert_eq!(s.cor_favorito(1).unwrap().as_deref(), Some("verde"));
        s.definir_cor_favorito(1, Some("   ")).unwrap();
        assert_eq!(s.cor_favorito(1).unwrap(), None);
        s.definir_cor_favorito(1, Some("azul")).unwrap();
        s.definir_cor_favorito(1, None).unwrap();
        assert_eq!(s.cor_favorito(1).unwrap(), None);
        // Não favoritado => None, sem erro.
        assert_eq!(s.cor_favorito(999).unwrap(), None);
    }

    #[test]
    fn filtrar_e_ordenar_por_cor() {
        let s = servico();
        s.toggle_favorito(1).unwrap(); // sem cor
        s.toggle_favorito(500).unwrap();
        s.toggle_favorito(501).unwrap();
        s.definir_cor_favorito(500, Some("amarelo")).unwrap();
        s.definir_cor_favorito(501, Some("verde")).unwrap();

        // Filtro por cor exata.
        assert_eq!(s.favoritos_por_cor(Some("amarelo")).unwrap().len(), 1);
        assert_eq!(s.favoritos_por_cor(Some("verde")).unwrap().len(), 1);
        // Filtro sem cor (favorito binário).
        assert_eq!(s.favoritos_por_cor(None).unwrap().len(), 1);
        assert_eq!(
            s.favoritos_filtrados(CorFiltro::SemCor, None, OrdenarFavoritos::Recente)
                .unwrap()
                .len(),
            1
        );
        // Sem filtro.
        assert_eq!(s.favoritos().unwrap().len(), 3);

        // Ordenação por cor: coloridos primeiro (alfabético), sem cor por último.
        let ord = s
            .favoritos_filtrados(CorFiltro::Qualquer, None, OrdenarFavoritos::Cor)
            .unwrap();
        assert_eq!(ord.len(), 3);
        assert_eq!(ord[0].cor.as_deref(), Some("amarelo"));
        assert_eq!(ord[1].cor.as_deref(), Some("verde"));
        assert_eq!(ord[2].cor, None);
    }

    #[test]
    fn tags_favorito_add_filter_remove() {
        let s = servico();
        s.toggle_favorito(1).unwrap();
        s.toggle_favorito(500).unwrap();

        // Tag em versículo não favoritado => erro.
        assert!(s.adicionar_tag_favorito(999, "estudo").is_err());
        // Tag vazia ignorada.
        s.adicionar_tag_favorito(1, "   ").unwrap();
        assert!(s.tags().unwrap().is_empty());

        s.adicionar_tag_favorito(1, "estudo").unwrap();
        s.adicionar_tag_favorito(1, "oração").unwrap();
        s.adicionar_tag_favorito(1, "estudo").unwrap(); // duplicada ignorada
        s.adicionar_tag_favorito(500, "estudo").unwrap();

        // tags_favorito ordenada.
        assert_eq!(s.tags_favorito(1).unwrap(), vec!["estudo", "oração"]);
        // tags_favorito de não favoritado => vazio.
        assert!(s.tags_favorito(999).unwrap().is_empty());
        // catálogo global.
        assert_eq!(s.tags().unwrap(), vec!["estudo", "oração"]);

        // favorito carrega tags.
        let f1 = s
            .favoritos()
            .unwrap()
            .into_iter()
            .find(|f| f.versiculo_id == 1)
            .unwrap();
        assert_eq!(f1.tags, vec!["estudo", "oração"]);

        // filtrar por tag (case-insensitive).
        assert_eq!(s.favoritos_por_tag("ESTUDO").unwrap().len(), 2);
        assert_eq!(s.favoritos_por_tag("oração").unwrap().len(), 1);
        // filtrar por cor + tag combinados.
        s.definir_cor_favorito(1, Some("azul")).unwrap();
        let combo = s
            .favoritos_filtrados(
                CorFiltro::Cor("azul".into()),
                Some("estudo"),
                OrdenarFavoritos::Recente,
            )
            .unwrap();
        assert_eq!(combo.len(), 1);
        assert_eq!(combo[0].versiculo_id, 1);

        // ordenação por tag.
        let ord = s
            .favoritos_filtrados(CorFiltro::Qualquer, None, OrdenarFavoritos::Tag)
            .unwrap();
        assert!(ord[0].tags.contains(&"estudo".to_string()));

        // remover tag; catálogo preserva a tag.
        s.remover_tag_favorito(1, "estudo").unwrap();
        assert_eq!(s.tags_favorito(1).unwrap(), vec!["oração"]);
        assert!(s.tags().unwrap().contains(&"estudo".to_string()));
    }

    #[test]
    fn migracao_v1_para_v2_testada() {
        let caminho = caminho_temp("migracao-v1.db");
        remover_temp(&caminho);
        {
            let conn = rusqlite::Connection::open(&caminho).unwrap();
            conn.execute_batch(
                "CREATE TABLE livros (id INTEGER PRIMARY KEY, nome TEXT NOT NULL, abreviacao TEXT NOT NULL, \
                 testamento TEXT NOT NULL, ordem INTEGER NOT NULL, capitulos_total INTEGER NOT NULL);
                 CREATE TABLE capitulos (id INTEGER PRIMARY KEY, livro_id INTEGER NOT NULL, numero INTEGER NOT NULL, \
                 versiculos_total INTEGER NOT NULL, UNIQUE(livro_id, numero));
                 CREATE TABLE versiculos (id INTEGER PRIMARY KEY, livro_id INTEGER NOT NULL, capitulo INTEGER NOT NULL, \
                 numero INTEGER NOT NULL, texto TEXT NOT NULL, UNIQUE(livro_id, capitulo, numero));
                 CREATE TABLE favoritos (id INTEGER PRIMARY KEY, versiculo_id INTEGER NOT NULL UNIQUE, \
                 criado_em DATETIME DEFAULT CURRENT_TIMESTAMP);
                 CREATE TABLE anotacoes (id INTEGER PRIMARY KEY, versiculo_id INTEGER NOT NULL, titulo TEXT NOT NULL, \
                 conteudo TEXT NOT NULL, criado_em DATETIME DEFAULT CURRENT_TIMESTAMP, atualizado_em DATETIME DEFAULT CURRENT_TIMESTAMP);
                 CREATE TABLE historico_leitura (id INTEGER PRIMARY KEY, livro_id INTEGER NOT NULL, capitulo INTEGER NOT NULL, \
                 acessado_em DATETIME DEFAULT CURRENT_TIMESTAMP);
                 CREATE TABLE historico_versiculos (id INTEGER PRIMARY KEY AUTOINCREMENT, versiculo_id INTEGER NOT NULL, \
                 acessado_em DATETIME DEFAULT CURRENT_TIMESTAMP);
                 CREATE TABLE configuracoes (chave TEXT PRIMARY KEY, valor TEXT NOT NULL);
                 INSERT INTO livros (id, nome, abreviacao, testamento, ordem, capitulos_total) \
                 VALUES (1, 'Gênesis', 'Gn', 'Antigo', 1, 1);
                 INSERT INTO capitulos (id, livro_id, numero, versiculos_total) VALUES (1, 1, 1, 1);
                 INSERT INTO versiculos (id, livro_id, capitulo, numero, texto) VALUES (1, 1, 1, 1, 'No princípio');
                 INSERT INTO favoritos (versiculo_id) VALUES (1);
                 PRAGMA user_version = 1;",
            )
            .unwrap();
        }

        let s = SqliteBibliaService::open_path(&caminho).unwrap();
        // Dado v1 preservado; coluna cor adicionada com NULL.
        assert_eq!(s.favoritos().unwrap().len(), 1);
        assert_eq!(s.favoritos().unwrap()[0].cor, None);
        assert!(s.tags_favorito(1).unwrap().is_empty());
        // user_version bump.
        let v: i32 = s
            .conn
            .query_row("PRAGMA user_version", [], |r| r.get(0))
            .unwrap();
        assert_eq!(v, VERSAO_SCHEMA);
        // Novas tabelas criadas.
        for t in [
            "tags",
            "favorito_tags",
            "planos_leitura",
            "plano_itens",
            "plano_progresso",
            "capitulos_lidos",
            "anotacao_tags",
            "marcadores_trecho",
        ] {
            let n: i64 = s
                .conn
                .query_row(
                    "SELECT COUNT(*) FROM sqlite_master WHERE type='table' AND name=?1",
                    params![t],
                    |r| r.get(0),
                )
                .unwrap();
            assert_eq!(n, 1, "tabela {t} deveria existir");
        }
        // Operações novas funcionam e dado v1 intacto.
        s.definir_cor_favorito(1, Some("amarelo")).unwrap();
        s.adicionar_tag_favorito(1, "x").unwrap();
        assert_eq!(s.cor_favorito(1).unwrap().as_deref(), Some("amarelo"));
        remover_temp(&caminho);
    }

    #[test]
    fn exportar_importar_cor_tags_round_trip_v2() {
        let origem = servico();
        origem.toggle_favorito(1).unwrap();
        origem.toggle_favorito(500).unwrap();
        origem.definir_cor_favorito(1, Some("amarelo")).unwrap();
        origem.adicionar_tag_favorito(1, "estudo").unwrap();
        origem.adicionar_tag_favorito(1, "oração").unwrap();

        let caminho = caminho_temp("fav-v2.json");
        origem.exportar(&caminho).unwrap();
        let json: Value =
            serde_json::from_str(&std::fs::read_to_string(&caminho).unwrap()).unwrap();
        assert_eq!(json["schema_versao"], VERSAO_EXPORTACAO);
        let favs = json["favoritos"].as_array().unwrap();
        let f1 = favs.iter().find(|f| f["versiculo_id"] == 1).unwrap();
        assert_eq!(f1["cor"], "amarelo");
        assert_eq!(f1["tags"].as_array().unwrap().len(), 2);
        // Favorito binário exporta cor null.
        let f500 = favs.iter().find(|f| f["versiculo_id"] == 500).unwrap();
        assert!(f500["cor"].is_null());

        let destino = servico();
        destino.importar(&caminho).unwrap();
        let imp = destino
            .favoritos()
            .unwrap()
            .into_iter()
            .find(|f| f.versiculo_id == 1)
            .unwrap();
        assert_eq!(imp.cor.as_deref(), Some("amarelo"));
        assert_eq!(imp.tags, vec!["estudo", "oração"]);
        assert_eq!(destino.favoritos_por_tag("estudo").unwrap().len(), 1);
        remover_temp(&caminho);
    }

    #[test]
    fn importar_retrocompat_v1_sem_cor_tags() {
        let s = servico();
        let caminho = caminho_temp("fav-v1.json");
        // Export v1: schema_versao=1, favoritos sem cor/tags.
        std::fs::write(
            &caminho,
            r#"{"schema_versao": 1, "favoritos": [{"id": 1, "versiculo_id": 1}],
                "anotacoes": [], "historico": [], "historico_versiculos": []}"#,
        )
        .unwrap();
        s.importar(&caminho).unwrap();
        let f = &s.favoritos().unwrap()[0];
        assert_eq!(f.cor, None);
        assert!(f.tags.is_empty());
        remover_temp(&caminho);
    }

    // ===================== Issue #59: planos de leitura =====================

    #[test]
    fn planos_embutidos_offline() {
        let s = servico();
        let planos = s.planos().unwrap();
        let slugs: Vec<&str> = planos.iter().filter_map(|p| p.slug.as_deref()).collect();
        for slug in ["biblia-1-ano", "nt-90-dias", "salmos-proverbios", "at-nt"] {
            assert!(slugs.contains(&slug), "plano embutido ausente: {slug}");
        }
        assert!(planos.iter().all(|p| p.embutido || p.slug.is_none()));
        // Ao menos os 4 embutidos.
        assert!(planos.iter().filter(|p| p.embutido).count() >= 4);
    }

    #[test]
    fn plano_biblia_1_ano_estrutura() {
        let s = servico();
        let p = s.plano_por_slug("biblia-1-ano").unwrap().unwrap();
        assert_eq!(p.total_dias, 365);
        let itens = s.plano_itens(p.id, None).unwrap();
        assert_eq!(itens.len(), 1189, "todos os capítulos");
        // Cada dia 1..=365 tem pelo menos um item.
        let dias: std::collections::BTreeSet<i32> = itens.iter().map(|i| i.dia).collect();
        assert_eq!(dias.len(), 365);
        assert!(!itens.iter().any(|i| i.concluido));
    }

    #[test]
    fn plano_nt_90_dias_estrutura() {
        let s = servico();
        let p = s.plano_por_slug("nt-90-dias").unwrap().unwrap();
        assert_eq!(p.total_dias, 90);
        assert_eq!(s.plano_itens(p.id, None).unwrap().len(), 260);
    }

    #[test]
    fn plano_salmos_proverbios_estrutura() {
        let s = servico();
        let p = s.plano_por_slug("salmos-proverbios").unwrap().unwrap();
        assert_eq!(p.total_dias, 30);
        assert_eq!(s.plano_itens(p.id, None).unwrap().len(), 181);
    }

    #[test]
    fn plano_at_nt_paralelo() {
        let s = servico();
        let p = s.plano_por_slug("at-nt").unwrap().unwrap();
        assert_eq!(p.total_dias, 365);
        // AT (929) + NT (260) = 1189, distribuídos em paralelo.
        assert_eq!(s.plano_itens(p.id, None).unwrap().len(), 1189);
    }

    #[test]
    fn plano_hoje_e_marcar_concluido() {
        let s = servico();
        let p = s.plano_por_slug("biblia-1-ano").unwrap().unwrap();
        let hoje = s.plano_hoje(p.id).unwrap().unwrap();
        assert_eq!(hoje.dia, 1); // inicio NULL => dia 1
        assert!(!hoje.itens.is_empty());
        assert!(hoje.itens.iter().all(|i| !i.concluido));

        // Marcar o primeiro item do dia 1.
        let item = hoje.itens[0].clone();
        s.marcar_concluido(p.id, item.dia, item.livro_id, item.capitulo, true)
            .unwrap();
        let hoje2 = s.plano_hoje(p.id).unwrap().unwrap();
        let marcado = hoje2
            .itens
            .iter()
            .find(|i| i.livro_id == item.livro_id && i.capitulo == item.capitulo)
            .unwrap();
        assert!(marcado.concluido);

        // Desmarcar.
        s.marcar_concluido(p.id, item.dia, item.livro_id, item.capitulo, false)
            .unwrap();
        assert!(s
            .plano_hoje(p.id)
            .unwrap()
            .unwrap()
            .itens
            .iter()
            .all(|i| !i.concluido));

        // Item inexistente => erro.
        assert!(s
            .marcar_concluido(p.id, 9999, item.livro_id, item.capitulo, true)
            .is_err());
        // Plano inexistente => plano_hoje None.
        assert!(s.plano_hoje(999999).unwrap().is_none());
    }

    #[test]
    fn progresso_calcula_percentual_e_dias() {
        let s = servico();
        let id = s.criar_plano("Meu plano", Some("teste")).unwrap();
        // livro 1 (Gênesis) caps 1,2 no dia 1; cap 3 no dia 2.
        s.adicionar_plano_item(id, 1, 1, 1).unwrap();
        s.adicionar_plano_item(id, 1, 1, 2).unwrap();
        s.adicionar_plano_item(id, 2, 1, 3).unwrap();
        let p = s.plano(id).unwrap().unwrap();
        assert!(!p.embutido);
        assert_eq!(p.total_dias, 2);

        let prog0 = s.progresso(id).unwrap();
        assert_eq!(prog0.total_itens, 3);
        assert_eq!(prog0.itens_concluidos, 0);
        assert_eq!(prog0.restante, 3);
        assert_eq!(prog0.percentual, 0.0);
        assert_eq!(prog0.dias_concluidos, 0);

        s.marcar_concluido(id, 1, 1, 1, true).unwrap();
        s.marcar_concluido(id, 1, 1, 2, true).unwrap();
        let prog1 = s.progresso(id).unwrap();
        assert_eq!(prog1.itens_concluidos, 2);
        assert_eq!(prog1.restante, 1);
        assert!((prog1.percentual - 200.0 / 3.0).abs() < 1e-9);
        assert_eq!(prog1.dias_concluidos, 1); // dia 1 completo

        s.marcar_concluido(id, 2, 1, 3, true).unwrap();
        let prog2 = s.progresso(id).unwrap();
        assert_eq!(prog2.percentual, 100.0);
        assert_eq!(prog2.dias_concluidos, 2);
        assert_eq!(prog2.restante, 0);
    }

    #[test]
    fn streak_conta_dias_do_plano() {
        let s = servico();
        let id = s.criar_plano("S", None).unwrap();
        for dia in 1..=3 {
            s.adicionar_plano_item(id, dia, 1, dia).unwrap();
        }
        // hoje é o dia 3 (início há 2 dias).
        let inicio = (chrono::Local::now().date_naive() - chrono::Duration::days(2))
            .format("%Y-%m-%d")
            .to_string();
        s.conn
            .execute(
                "UPDATE planos_leitura SET inicio = ?1 WHERE id = ?2",
                params![inicio, id],
            )
            .unwrap();
        s.marcar_concluido(id, 1, 1, 1, true).unwrap();
        s.marcar_concluido(id, 2, 1, 2, true).unwrap();
        assert_eq!(
            s.progresso(id).unwrap().streak,
            2,
            "dias 1-2 completos, dia atual incompleto"
        );
        s.marcar_concluido(id, 3, 1, 3, true).unwrap();
        assert_eq!(s.progresso(id).unwrap().streak, 3);
    }

    #[test]
    fn marcadores_trecho_crud_validacao_e_exportacao() {
        let s = servico();
        let id = s
            .criar_marcador_trecho(1, 1, 1, 3, Some("ouro"), "criação")
            .unwrap();
        let lista = s.marcadores_trecho_capitulo(1, 1).unwrap();
        assert_eq!(lista.len(), 1);
        assert_eq!(lista[0].versiculo_inicio, 1);
        assert_eq!(lista[0].versiculo_fim, 3);
        assert_eq!(lista[0].cor.as_deref(), Some("ouro"));
        assert_eq!(lista[0].nota, "criação");
        // Intervalo inválido e além do capítulo.
        assert!(s.criar_marcador_trecho(1, 1, 5, 2, None, "").is_err());
        assert!(s.criar_marcador_trecho(1, 1, 1, 9999, None, "").is_err());
        assert!(s.criar_marcador_trecho(9999, 1, 1, 1, None, "").is_err());
        // Relatório TXT/PDF menciona o trecho.
        assert!(s
            .linhas_relatorio()
            .unwrap()
            .iter()
            .any(|l| l.contains("1,1–3") && l.contains("trecho")));
        // Export/import preserva (e importar restaura após remover).
        let caminho = std::env::temp_dir().join("biblia-sagrada-trechos-teste.json");
        s.exportar(&caminho).unwrap();
        let conteudo = std::fs::read_to_string(&caminho).unwrap();
        assert!(conteudo.contains("marcadores_trecho"));
        s.remover_marcador_trecho(id).unwrap();
        assert!(s.marcadores_trecho_capitulo(1, 1).unwrap().is_empty());
        s.importar(&caminho).unwrap();
        assert_eq!(s.marcadores_trecho_capitulo(1, 1).unwrap().len(), 1);
        assert!(s.remover_marcador_trecho(999_999).is_err());
        let _ = std::fs::remove_file(&caminho);
    }

    #[test]
    fn pausar_retomar_repetir_e_mesclar_planos() {
        let s = servico();
        let id = s.criar_plano("P", None).unwrap();
        for dia in 1..=10 {
            s.adicionar_plano_item(id, dia, 1, dia.min(3)).unwrap();
        }
        let quatro_atras = (chrono::Local::now().date_naive() - chrono::Duration::days(4))
            .format("%Y-%m-%d")
            .to_string();
        s.conn
            .execute(
                "UPDATE planos_leitura SET inicio = ?1 WHERE id = ?2",
                params![quatro_atras, id],
            )
            .unwrap();
        assert_eq!(s.plano_hoje(id).unwrap().unwrap().dia, 5);

        // Pausa: congela a referência. Simula pausa de 2 dias atrás.
        s.pausar_plano(id).unwrap();
        assert!(s.plano_pausado(id).unwrap());
        let dois_atras = (chrono::Local::now().date_naive() - chrono::Duration::days(2))
            .format("%Y-%m-%d")
            .to_string();
        s.conn
            .execute(
                "UPDATE planos_leitura SET pausado_em = ?1 WHERE id = ?2",
                params![dois_atras, id],
            )
            .unwrap();
        assert_eq!(s.plano_hoje(id).unwrap().unwrap().dia, 3, "dia congelado");
        // Retomar desloca o início pelos dias pausados e mantém o dia.
        s.retomar_plano(id).unwrap();
        assert!(!s.plano_pausado(id).unwrap());
        assert_eq!(s.plano_hoje(id).unwrap().unwrap().dia, 3);
        // Desmarcar a pausa de novo é idempotente.
        s.retomar_plano(id).unwrap();

        // Repetir: ciclo quando passa do total.
        s.set_plano_repetir(id, true).unwrap();
        assert!(s.plano_repetir(id).unwrap());
        s.conn
            .execute(
                "UPDATE planos_leitura SET inicio = ?1 WHERE id = ?2",
                params![quatro_atras, id],
            )
            .unwrap();
        assert_eq!(s.plano_hoje(id).unwrap().unwrap().dia, 5); // (4 % 10) + 1

        // Mesclar um plano no outro.
        let origem = s.criar_plano("O", None).unwrap();
        s.adicionar_plano_item(origem, 1, 1, 1).unwrap();
        s.adicionar_plano_item(origem, 2, 1, 2).unwrap();
        let adicionados = s.mesclar_planos(id, origem).unwrap();
        assert_eq!(adicionados, 2);
        assert_eq!(s.plano(id).unwrap().unwrap().total_dias, 12);
        assert!(s.plano(origem).unwrap().unwrap().total_dias >= 2);
        assert!(s.mesclar_planos(id, id).is_err());
    }

    #[test]
    fn repetir_ciclo_atual_ignora_progresso_anterior() {
        let s = servico();
        let id = s.criar_plano("Ciclo", None).unwrap();
        s.adicionar_plano_item(id, 1, 1, 1).unwrap();
        s.adicionar_plano_item(id, 2, 1, 2).unwrap();
        s.set_plano_repetir(id, true).unwrap();
        let hoje = chrono::Local::now().date_naive();
        // Início há 5 dias num plano de 2 dias: decorridos=5, o ciclo atual
        // (2) começou há 1 dia e o dia atual é 2.
        let cinco_atras = (hoje - chrono::Duration::days(5))
            .format("%Y-%m-%d")
            .to_string();
        s.conn
            .execute(
                "UPDATE planos_leitura SET inicio = ?1 WHERE id = ?2",
                params![cinco_atras, id],
            )
            .unwrap();
        assert_eq!(s.plano_hoje(id).unwrap().unwrap().dia, 2);
        // Progresso concluído há 3 dias (ciclo anterior) não pode contar.
        let tres_atras = (hoje - chrono::Duration::days(3))
            .format("%Y-%m-%d 12:00:00")
            .to_string();
        s.conn
            .execute(
                "INSERT INTO plano_progresso (plano_id, dia, livro_id, capitulo, concluido_em) \
                 VALUES (?1, 1, 1, 1, ?2)",
                params![id, tres_atras],
            )
            .unwrap();
        assert!(
            !s.plano_itens(id, Some(1)).unwrap()[0].concluido,
            "progresso do ciclo anterior não conta no ciclo atual"
        );
        assert_eq!(s.progresso(id).unwrap().percentual, 0.0);
        // Concluir no ciclo atual conta normalmente.
        s.marcar_concluido(id, 1, 1, 1, true).unwrap();
        assert!(s.plano_itens(id, Some(1)).unwrap()[0].concluido);
        assert_eq!(s.progresso(id).unwrap().percentual, 50.0);
    }

    #[test]
    fn exportar_importar_preserva_capitulos_lidos_flags_e_config() {
        let s = servico();
        s.marcar_capitulo_lido(1, 1, true).unwrap();
        s.marcar_capitulo_lido(1, 2, true).unwrap();
        let plano_id = s.criar_plano("RoundTrip", None).unwrap();
        s.adicionar_plano_item(plano_id, 1, 1, 1).unwrap();
        s.set_plano_repetir(plano_id, true).unwrap();
        s.pausar_plano(plano_id).unwrap();
        s.set_configuracao(crate::data::models::chaves_config::REDUCE_MOTION, "true")
            .unwrap();
        s.set_configuracao(crate::data::models::chaves_config::ESCALA_GLOBAL, "1.5")
            .unwrap();
        s.set_configuracao(
            crate::data::models::chaves_config::ATALHO_PROXIMO_CAPITULO,
            "N",
        )
        .unwrap();
        s.set_configuracao(
            crate::data::models::chaves_config::ATALHO_CAPITULO_ANTERIOR,
            "P",
        )
        .unwrap();
        s.set_configuracao(
            crate::data::models::chaves_config::BUSCA_ESCOPO,
            "favoritos",
        )
        .unwrap();
        s.set_configuracao(crate::data::models::chaves_config::BUSCA_LIMITE, "25")
            .unwrap();

        let caminho = std::env::temp_dir().join("biblia-sagrada-roundtrip120-teste.json");
        s.exportar(&caminho).unwrap();
        // Desfaz tudo e importa de volta.
        s.marcar_capitulo_lido(1, 1, false).unwrap();
        s.marcar_capitulo_lido(1, 2, false).unwrap();
        s.retomar_plano(plano_id).unwrap();
        s.set_plano_repetir(plano_id, false).unwrap();
        s.set_configuracao(crate::data::models::chaves_config::ESCALA_GLOBAL, "1.0")
            .unwrap();
        s.importar(&caminho).unwrap();

        assert!(s.capitulo_lido(1, 1).unwrap());
        assert!(s.capitulo_lido(1, 2).unwrap());
        assert!(s.plano_pausado(plano_id).unwrap());
        assert!(s.plano_repetir(plano_id).unwrap());
        let cfg = s.configuracoes().unwrap();
        assert!(cfg.reduce_motion);
        assert!((cfg.escala_global - 1.5).abs() < 0.001);
        assert_eq!(cfg.atalho_proximo_capitulo, "N");
        assert_eq!(cfg.atalho_capitulo_anterior, "P");
        assert_eq!(cfg.busca_escopo, "favoritos");
        assert_eq!(cfg.busca_limite, 25);
        let _ = std::fs::remove_file(&caminho);
    }

    #[test]
    fn tags_em_anotacoes_e_relatorio() {
        let s = servico();
        s.salvar_anotacao(1, "Reflexão", "conteúdo").unwrap();
        let id = s.anotacoes().unwrap()[0].id;
        s.adicionar_tag_anotacao(id, "promessa").unwrap();
        s.adicionar_tag_anotacao(id, "estudo").unwrap();
        assert_eq!(s.anotacoes().unwrap()[0].tags, vec!["estudo", "promessa"]);
        s.remover_tag_anotacao(id, "estudo").unwrap();
        assert_eq!(s.anotacoes().unwrap()[0].tags, vec!["promessa"]);

        // Relatório TXT/PDF com marcador e tags de favoritos.
        s.toggle_favorito(1).unwrap();
        s.definir_cor_favorito(1, Some("ouro")).unwrap();
        s.adicionar_tag_favorito(1, "fé").unwrap();
        let linhas = s.linhas_relatorio().unwrap();
        assert!(linhas[0].contains("marcador: ouro"), "{:?}", linhas[0]);
        assert!(linhas[0].contains("tags: fé"), "{:?}", linhas[0]);
    }

    #[test]
    fn tempo_leitura_registra_soma_e_consulta() {
        let s = servico();
        let hoje = hoje_iso();
        s.registrar_tempo_leitura(90).unwrap();
        s.registrar_tempo_leitura(30).unwrap();
        s.registrar_tempo_leitura(0).unwrap();
        let dias = s.tempo_leitura_entre("2000-01-01", "2999-01-01").unwrap();
        assert_eq!(dias, vec![(hoje, 120)]);
    }

    #[test]
    fn importar_recusa_arquivo_acima_do_limite() {
        let s = servico();
        let caminho = std::env::temp_dir().join("biblia-sagrada-import-gigante-teste.json");
        let arquivo = std::fs::File::create(&caminho).unwrap();
        arquivo
            .set_len(LIMITE_IMPORTACAO_BYTES + 1)
            .expect("criar arquivo esparso acima do limite");
        drop(arquivo);
        let erro = s.importar(&caminho).unwrap_err().to_string();
        assert!(erro.contains("muito grande"), "{erro}");
        let _ = std::fs::remove_file(&caminho);
    }

    #[test]
    fn validar_backup_aceita_backup_integro_e_recusa_inexistente() {
        let s = servico();
        assert!(s
            .validar_backup(std::path::Path::new("/nao/existe.db"))
            .is_err());
        let dir = std::env::temp_dir().join(format!(
            "biblia-sagrada-validar-teste-{}",
            std::process::id()
        ));
        let backup = crate::data::backup::fazer_backup(&s.conn, &dir, 7).unwrap();
        s.validar_backup(&backup).unwrap();
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[cfg(unix)]
    #[test]
    fn banco_e_backup_com_permissao_0600() {
        use std::os::unix::fs::PermissionsExt;
        let base =
            std::env::temp_dir().join(format!("biblia-sagrada-perm-teste-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        std::fs::create_dir_all(&base).unwrap();
        let caminho = base.join("biblia.db");
        let s = SqliteBibliaService::open_path(&caminho).unwrap();
        let modo = std::fs::metadata(&caminho).unwrap().permissions().mode();
        assert_eq!(modo & 0o777, 0o600, "biblia.db deve ser 0600");
        let dir = base.join("backups");
        let backup = crate::data::backup::fazer_backup(&s.conn, &dir, 7).unwrap();
        let modo_backup = std::fs::metadata(&backup).unwrap().permissions().mode();
        assert_eq!(modo_backup & 0o777, 0o600, "backup deve ser 0600");
        drop(s);
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn reiniciar_plano_limpa_progresso() {
        let s = servico();
        let id = s.criar_plano("R", None).unwrap();
        s.adicionar_plano_item(id, 1, 1, 1).unwrap();
        s.marcar_concluido(id, 1, 1, 1, true).unwrap();
        assert_eq!(s.progresso(id).unwrap().itens_concluidos, 1);
        s.reiniciar_plano(id).unwrap();
        let prog = s.progresso(id).unwrap();
        assert_eq!(prog.itens_concluidos, 0);
        assert_eq!(prog.dia_atual, 1);
        assert!(s.plano(id).unwrap().unwrap().inicio.is_some());
    }

    #[test]
    fn dia_atual_calendario_desde_inicio() {
        let s = servico();
        let id = s.criar_plano("D", None).unwrap();
        s.adicionar_plano_item(id, 1, 1, 1).unwrap();
        s.adicionar_plano_item(id, 2, 1, 2).unwrap();
        s.adicionar_plano_item(id, 3, 1, 3).unwrap();
        // inicio = ontem => hoje é dia 2.
        let ontem = (chrono::Local::now().date_naive() - chrono::Duration::days(1))
            .format("%Y-%m-%d")
            .to_string();
        s.conn
            .execute(
                "UPDATE planos_leitura SET inicio = ?1 WHERE id = ?2",
                params![ontem, id],
            )
            .unwrap();
        assert_eq!(s.plano_hoje(id).unwrap().unwrap().dia, 2);
        // dia_atual limitado a total_dias.
        let antigo = "2000-01-01".to_string();
        s.conn
            .execute(
                "UPDATE planos_leitura SET inicio = ?1 WHERE id = ?2",
                params![antigo, id],
            )
            .unwrap();
        assert_eq!(s.plano_hoje(id).unwrap().unwrap().dia, 3);
    }

    #[test]
    fn plano_custom_adicionar_remover_itens() {
        let s = servico();
        assert!(s.criar_plano("   ", None).is_err());
        let id = s.criar_plano("Custom", Some("d")).unwrap();
        // capítulo inexistente => erro.
        assert!(s.adicionar_plano_item(id, 1, 1, 9999).is_err());
        assert!(s.adicionar_plano_item(99999, 1, 1, 1).is_err());
        assert!(s.adicionar_plano_item(id, 0, 1, 1).is_err());
        s.adicionar_plano_item(id, 1, 1, 1).unwrap();
        s.adicionar_plano_item(id, 2, 1, 2).unwrap();
        assert_eq!(s.plano(id).unwrap().unwrap().total_dias, 2);
        // duplicado ignorado.
        s.adicionar_plano_item(id, 1, 1, 1).unwrap();
        assert_eq!(s.plano_itens(id, None).unwrap().len(), 2);
        s.remover_plano_item(id, 2, 1, 2).unwrap();
        assert_eq!(s.plano(id).unwrap().unwrap().total_dias, 1);
        s.remover_plano(id).unwrap();
        assert!(s.plano(id).unwrap().is_none());
    }

    #[test]
    fn planos_embutidos_nao_removiveis() {
        let s = servico();
        let p = s.plano_por_slug("biblia-1-ano").unwrap().unwrap();
        assert!(s.remover_plano(p.id).is_err());
        assert!(s.remover_plano(999999).is_err());
        assert!(s.plano_por_slug("biblia-1-ano").unwrap().is_some());
    }

    #[test]
    fn exportar_importar_planos_round_trip() {
        let origem = servico();
        let id = origem.criar_plano("Custom", Some("x")).unwrap();
        origem.adicionar_plano_item(id, 1, 1, 1).unwrap();
        origem.adicionar_plano_item(id, 1, 1, 2).unwrap();
        origem.marcar_concluido(id, 1, 1, 1, true).unwrap();

        let caminho = caminho_temp("planos.json");
        origem.exportar(&caminho).unwrap();
        let json: Value =
            serde_json::from_str(&std::fs::read_to_string(&caminho).unwrap()).unwrap();
        let planos = json["planos_leitura"].as_array().unwrap();
        assert!(planos.iter().any(|p| p["slug"] == "biblia-1-ano"));
        let custom = planos.iter().find(|p| p["nome"] == "Custom").unwrap();
        assert_eq!(custom["itens"].as_array().unwrap().len(), 2);
        assert_eq!(custom["progresso"].as_array().unwrap().len(), 1);

        let destino = servico();
        destino.importar(&caminho).unwrap();
        let nomes: Vec<String> = destino
            .planos()
            .unwrap()
            .into_iter()
            .map(|p| p.nome)
            .collect();
        assert!(nomes.contains(&"Custom".to_string()));
        // progresso restaurado.
        let custom_d = destino
            .planos()
            .unwrap()
            .into_iter()
            .find(|p| p.nome == "Custom")
            .unwrap();
        assert_eq!(destino.progresso(custom_d.id).unwrap().itens_concluidos, 1);
        // embutidos restaurados.
        assert!(destino.plano_por_slug("biblia-1-ano").unwrap().is_some());
        remover_temp(&caminho);
    }

    #[test]
    fn busca_frase_proximas_e_anotacoes_fts() {
        let s = servico();
        let pag = Paginacao::nova(1, 10);

        // Frase exata vs todas as palavras.
        let frase = s
            .buscar_paginado_modo(
                "no princípio",
                None,
                None,
                ModoBusca::FraseExata,
                5,
                EscopoBusca::Versiculos,
                pag,
            )
            .unwrap();
        assert!(frase.total >= 1);
        assert!(frase.itens.iter().any(|i| i.versiculo_id == 1));
        let invertida = s
            .buscar_paginado_modo(
                "princípio no",
                None,
                None,
                ModoBusca::FraseExata,
                5,
                EscopoBusca::Versiculos,
                pag,
            )
            .unwrap();
        assert_eq!(invertida.total, 0);

        // Palavras próximas: mesma frase dentro da janela.
        let perto = s
            .buscar_paginado_modo(
                "princípio Deus",
                None,
                None,
                ModoBusca::PalavrasProximas,
                5,
                EscopoBusca::Versiculos,
                pag,
            )
            .unwrap();
        assert!(perto.total >= 1);

        // FTS de anotações + deduplicação por versículo.
        s.salvar_anotacao(1, "Reflexão", "termo-unico-xyz").unwrap();
        s.salvar_anotacao(1, "Outra", "termo-unico-xyz").unwrap();
        let anot = s.buscar_anotacoes("termo-unico-xyz", pag).unwrap();
        assert_eq!(anot.total, 1);
        assert_eq!(anot.itens.len(), 1);
        assert_eq!(anot.itens[0].versiculo_id, 1);

        // Persistência de escopo/limite.
        s.set_configuracao(
            crate::data::models::chaves_config::BUSCA_ESCOPO,
            "anotacoes",
        )
        .unwrap();
        s.set_configuracao(crate::data::models::chaves_config::BUSCA_LIMITE, "100")
            .unwrap();
        let cfg = s.configuracoes().unwrap();
        assert_eq!(cfg.busca_escopo, "anotacoes");
        assert_eq!(cfg.busca_limite, 100);
    }

    #[test]
    fn plano_custom_renomear_e_ics() {
        let s = servico();
        let id = s.criar_plano("Rascunho", None).unwrap();
        s.renomear_plano(id, "Meu plano").unwrap();
        assert_eq!(s.plano(id).unwrap().unwrap().nome, "Meu plano");
        s.adicionar_plano_item(id, 1, 1, 1).unwrap();
        s.adicionar_plano_item(id, 1, 1, 2).unwrap();
        s.adicionar_plano_item(id, 2, 1, 3).unwrap();
        s.conn
            .execute(
                "UPDATE planos_leitura SET inicio = ?1 WHERE id = ?2",
                params!["2026-01-05", id],
            )
            .unwrap();

        let ics = s.plano_ics(id).unwrap();
        assert!(ics.starts_with("BEGIN:VCALENDAR"));
        assert!(ics.ends_with("END:VCALENDAR\r\n"));
        assert_eq!(ics.matches("BEGIN:VEVENT").count(), 2);
        assert!(ics.contains("DTSTART;VALUE=DATE:20260105"));
        assert!(ics.contains("DTSTART;VALUE=DATE:20260106"));
        assert!(ics.contains("SUMMARY:Meu plano — dia 1"));
        assert!(ics.contains("DESCRIPTION:Gn 1\\, Gn 2"));

        // Embutido não renomeia.
        let embutido = s.plano_por_slug("biblia-1-ano").unwrap().unwrap();
        assert!(s.renomear_plano(embutido.id, "x").is_err());
    }

    #[test]
    fn plano_ics_dobra_linhas_longas() {
        let s = servico();
        // Nome e descrição longos o bastante para estourar 75 octetos.
        let id = s
            .criar_plano(
                "Plano de leitura anual com nome deliberadamente muito longo para testar",
                None,
            )
            .unwrap();
        for capitulo in 1..=30 {
            s.adicionar_plano_item(id, 1, 1, capitulo).unwrap();
        }
        let ics = s.plano_ics(id).unwrap();
        assert!(ics.ends_with("END:VCALENDAR\r\n"));
        // RFC 5545: nenhuma linha física passa de 75 octetos.
        for linha in ics.split("\r\n") {
            assert!(
                linha.len() <= 75,
                "linha do .ics com {} octetos: {linha:?}",
                linha.len()
            );
        }
        // Desdobrar (remover CRLF + espaço) reconstrói as linhas lógicas.
        let desdobrado = ics.replace("\r\n ", "");
        assert!(desdobrado.contains("SUMMARY:Plano de leitura anual"));
        assert!(desdobrado.contains("DESCRIPTION:Gn 1\\, Gn 2"));
    }

    #[test]
    fn capitulo_lido_sincroniza_planos() {
        let s = SqliteBibliaService::open_in_memory_from_template().unwrap();
        let plano = s.plano_por_slug("biblia-1-ano").unwrap().unwrap();
        let item = s.plano_itens(plano.id, Some(1)).unwrap().remove(0);
        let antes = s.progresso(plano.id).unwrap().itens_concluidos;
        // O mesmo capítulo pode aparecer em mais de um plano; `alterados`
        // conta todos, então comparamos com a fatia deste plano.
        let no_plano = s
            .plano_itens(plano.id, None)
            .unwrap()
            .iter()
            .filter(|i| i.livro_id == item.livro_id && i.capitulo == item.capitulo)
            .count() as i64;

        let alterados = s
            .marcar_capitulo_lido(item.livro_id, item.capitulo, true)
            .unwrap();
        assert!(alterados >= no_plano as usize);
        assert!(s.capitulo_lido(item.livro_id, item.capitulo).unwrap());
        let depois = s.progresso(plano.id).unwrap().itens_concluidos;
        assert_eq!(depois, antes + no_plano);

        let removidos = s
            .marcar_capitulo_lido(item.livro_id, item.capitulo, false)
            .unwrap();
        assert_eq!(removidos, alterados);
        assert!(!s.capitulo_lido(item.livro_id, item.capitulo).unwrap());
        assert_eq!(s.progresso(plano.id).unwrap().itens_concluidos, antes);
    }

    #[test]
    fn marcar_concluido_marca_capitulo_lido() {
        let s = SqliteBibliaService::open_in_memory_from_template().unwrap();
        // Plano custom evita sobreposição com os embutidos.
        let plano = s.criar_plano("Teste", None).unwrap();
        s.adicionar_plano_item(plano, 1, 1, 1).unwrap();

        s.marcar_concluido(plano, 1, 1, 1, true).unwrap();
        assert!(s.capitulo_lido(1, 1).unwrap());

        s.marcar_concluido(plano, 1, 1, 1, false).unwrap();
        assert!(!s.capitulo_lido(1, 1).unwrap());
    }

    /// #173: tempo de leitura viaja no export (schema v6, formato v3) e
    /// exports antigos sem a chave mantêm o tempo atual.
    #[test]
    fn tempo_leitura_export_import_round_trip() {
        let origem = servico();
        origem.registrar_tempo_leitura(600).unwrap();
        let caminho = caminho_temp("tempo-leitura.json");
        origem.exportar(&caminho).unwrap();
        let json: Value =
            serde_json::from_str(&std::fs::read_to_string(&caminho).unwrap()).unwrap();
        assert_eq!(json["schema_versao"], VERSAO_EXPORTACAO);
        assert!(
            json["tempo_leitura"]
                .as_object()
                .unwrap()
                .values()
                .any(|v| v.as_i64() == Some(600)),
            "tempo_leitura deve sair no export: {json}"
        );

        let destino = servico();
        destino.importar(&caminho).unwrap();
        let dias = destino
            .tempo_leitura_entre("2000-01-01", "2999-01-01")
            .unwrap();
        assert_eq!(dias.len(), 1);
        assert_eq!(dias[0].1, 600);

        // Export antigo (sem tempo_leitura): mantém o tempo atual.
        let mut antigo = json.clone();
        antigo.as_object_mut().unwrap().remove("tempo_leitura");
        let caminho_antigo = caminho_temp("sem-tempo.json");
        std::fs::write(&caminho_antigo, antigo.to_string()).unwrap();
        destino.registrar_tempo_leitura(120).unwrap();
        destino.importar(&caminho_antigo).unwrap();
        let dias = destino
            .tempo_leitura_entre("2000-01-01", "2999-01-01")
            .unwrap();
        assert_eq!(dias[0].1, 720);

        remover_temp(&caminho);
        remover_temp(&caminho_antigo);
    }

    /// #174: chave de configuração fora da allowlist não é persistida;
    /// chave conhecida persiste.
    #[test]
    fn importar_chave_desconhecida_nao_persiste() {
        let s = servico();
        let caminho = caminho_temp("allowlist.json");
        std::fs::write(
            &caminho,
            json!({
                "schema_versao": 1,
                "configuracoes": {"tema": "escuro", "chave_lixo": "x", "outra": 42}
            })
            .to_string(),
        )
        .unwrap();
        s.importar(&caminho).unwrap();
        assert_eq!(s.configuracoes().unwrap().tema, Tema::Escuro);
        for chave in ["chave_lixo", "outra"] {
            let existe: i64 = s
                .conn
                .query_row(
                    "SELECT COUNT(*) FROM configuracoes WHERE chave = ?1",
                    params![chave],
                    |r| r.get(0),
                )
                .unwrap();
            assert_eq!(existe, 0, "chave {chave} não deveria ser persistida");
        }
        remover_temp(&caminho);
    }

    /// #188: importação seletiva só toca nas seções marcadas.
    #[test]
    fn importar_seletivo_so_anotacoes() {
        let origem = servico();
        origem.toggle_favorito(10).unwrap();
        origem
            .salvar_anotacao(3, "Estudo", "Só esta seção viaja")
            .unwrap();
        let caminho = caminho_temp("seletivo.json");
        origem.exportar(&caminho).unwrap();

        let destino = servico();
        destino.toggle_favorito(99).unwrap();
        destino
            .importar_seletivo(
                &caminho,
                &ImportacaoOpcoes {
                    favoritos: false,
                    anotacoes: true,
                    planos: false,
                    tempo_leitura: false,
                    configuracoes: false,
                    historico: false,
                    capitulos_lidos: false,
                },
            )
            .unwrap();
        // Favoritos intactos (continua o 99, não o 10 da origem).
        let favoritos = destino.favoritos().unwrap();
        assert_eq!(favoritos.len(), 1);
        assert_eq!(favoritos[0].versiculo_id, 99);
        // Anotações substituídas pela origem.
        assert_eq!(destino.anotacoes().unwrap()[0].titulo, "Estudo");
        remover_temp(&caminho);
    }

    /// #180 (serviço): descartar zera os dias registrados.
    #[test]
    fn descartar_tempo_leitura_zera() {
        let s = servico();
        s.registrar_tempo_leitura(300).unwrap();
        assert_eq!(
            s.tempo_leitura_entre("2000-01-01", "2999-01-01")
                .unwrap()
                .len(),
            1
        );
        s.descartar_tempo_leitura().unwrap();
        assert!(s
            .tempo_leitura_entre("2000-01-01", "2999-01-01")
            .unwrap()
            .is_empty());
    }

    /// #178 (serviço): capítulos lidos por livro para o seletor.
    #[test]
    fn capitulos_lidos_do_livro_lista() {
        let s = servico();
        s.marcar_capitulo_lido(1, 1, true).unwrap();
        s.marcar_capitulo_lido(1, 2, true).unwrap();
        s.marcar_capitulo_lido(2, 1, true).unwrap();
        let lidos = s.capitulos_lidos_do_livro(1).unwrap();
        assert!(lidos.contains(&1) && lidos.contains(&2) && lidos.len() == 2);
    }

    /// #191: pacote de tradução completo importa, vira opção selecionável
    /// e muda o texto lido; pacote incompleto é recusado sem gravar nada.
    #[test]
    fn pacote_traducao_importa_e_recusa_invalido() {
        let s = servico();
        assert!(s.traducoes_importadas().unwrap().is_empty());
        assert_eq!(
            s.versiculos(1, 1).unwrap()[0].texto,
            "No princípio, Deus criou os céus e a terra."
        );

        // Monta um pacote completo a partir da embutida, com prefixo.
        let versos: Vec<Value> = {
            let mut stmt = s
                .conn
                .prepare(
                    "SELECT livro_id, capitulo, numero, texto FROM versiculos \
                     ORDER BY livro_id, capitulo, numero",
                )
                .unwrap();
            let linhas = stmt
                .query_map([], |r| {
                    Ok(json!({
                        "livro_id": r.get::<_, i64>(0)?,
                        "capitulo": r.get::<_, i32>(1)?,
                        "numero": r.get::<_, i32>(2)?,
                        "texto": format!("T {}", r.get::<_, String>(3)?),
                    }))
                })
                .unwrap();
            linhas.collect::<std::result::Result<Vec<_>, _>>().unwrap()
        };
        let caminho = caminho_temp("ara.json");
        std::fs::write(
            &caminho,
            json!({"nome": "Almeida Teste", "versiculos": versos}).to_string(),
        )
        .unwrap();
        let nome = s.importar_pacote_traducao(&caminho).unwrap();
        assert_eq!(nome, "Almeida Teste");
        let importadas = s.traducoes_importadas().unwrap();
        assert_eq!(importadas.len(), 1);
        assert_eq!(importadas[0].nome, "Almeida Teste");

        // Embutida continua padrão até selecionar o pacote.
        assert!(s.versiculos(1, 1).unwrap()[0]
            .texto
            .starts_with("No princípio"));
        s.set_configuracao(
            crate::data::models::chaves_config::VERSAO_BIBLIA,
            "Almeida Teste",
        )
        .unwrap();
        assert!(s.versiculos(1, 1).unwrap()[0]
            .texto
            .starts_with("T No princípio"));
        s.set_configuracao(
            crate::data::models::chaves_config::VERSAO_BIBLIA,
            VERSAO_BIBLIA_PADRAO,
        )
        .unwrap();

        // Incompleto: recusado, nada muda.
        let caminho_ruim = caminho_temp("ruim.json");
        std::fs::write(
            &caminho_ruim,
            json!({"nome": "Quebrada", "versiculos": [{"livro_id": 1, "capitulo": 1, "numero": 1, "texto": "só um"}]}).to_string(),
        )
        .unwrap();
        let erro = s.importar_pacote_traducao(&caminho_ruim).unwrap_err();
        assert!(erro.to_string().contains("inválido"), "{erro}");
        assert_eq!(s.traducoes_importadas().unwrap().len(), 1);

        // JSON ilegível também é recusado com erro claro.
        let caminho_lixo = caminho_temp("lixo.json");
        std::fs::write(&caminho_lixo, "não é json").unwrap();
        assert!(s.importar_pacote_traducao(&caminho_lixo).is_err());

        remover_temp(&caminho);
        remover_temp(&caminho_ruim);
        remover_temp(&caminho_lixo);
    }
}

/// #96: índice FTS das anotações (título/conteúdo), com triggers e carga.
const ANOTACOES_FTS_SQL: &str = r#"
CREATE VIRTUAL TABLE IF NOT EXISTS anotacoes_fts USING fts5(
    titulo, conteudo, content='anotacoes', content_rowid='id',
    tokenize="unicode61 remove_diacritics 2"
);
CREATE TRIGGER IF NOT EXISTS anotacoes_fts_ai AFTER INSERT ON anotacoes BEGIN
    INSERT INTO anotacoes_fts(rowid, titulo, conteudo) VALUES (new.id, new.titulo, new.conteudo);
END;
CREATE TRIGGER IF NOT EXISTS anotacoes_fts_ad AFTER DELETE ON anotacoes BEGIN
    INSERT INTO anotacoes_fts(anotacoes_fts, rowid, titulo, conteudo) VALUES('delete', old.id, old.titulo, old.conteudo);
END;
CREATE TRIGGER IF NOT EXISTS anotacoes_fts_au AFTER UPDATE ON anotacoes BEGIN
    INSERT INTO anotacoes_fts(anotacoes_fts, rowid, titulo, conteudo) VALUES('delete', old.id, old.titulo, old.conteudo);
    INSERT INTO anotacoes_fts(rowid, titulo, conteudo) VALUES (new.id, new.titulo, new.conteudo);
END;
"#;

fn garantir_fts_anotacoes(conn: &Connection) -> Result<()> {
    conn.execute_batch(ANOTACOES_FTS_SQL)?;
    conn.execute(
        "INSERT INTO anotacoes_fts(rowid, titulo, conteudo)          SELECT a.id, a.titulo, a.conteudo FROM anotacoes a          WHERE NOT EXISTS (SELECT 1 FROM anotacoes_fts f WHERE f.rowid = a.id)",
        [],
    )?;
    Ok(())
}

// ---- helpers de #58/#59 (merge final-round) ----
const SCHEMA_V2_SQL: &str = r#"
CREATE TABLE IF NOT EXISTS tags (
    id INTEGER PRIMARY KEY,
    nome TEXT NOT NULL UNIQUE COLLATE NOCASE,
    criado_em DATETIME DEFAULT CURRENT_TIMESTAMP
);
CREATE TABLE IF NOT EXISTS favorito_tags (
    favorito_id INTEGER NOT NULL REFERENCES favoritos(id) ON DELETE CASCADE,
    tag_id INTEGER NOT NULL REFERENCES tags(id) ON DELETE CASCADE,
    PRIMARY KEY (favorito_id, tag_id)
);
CREATE INDEX IF NOT EXISTS idx_favorito_tags_tag ON favorito_tags(tag_id);
CREATE TABLE IF NOT EXISTS planos_leitura (
    id INTEGER PRIMARY KEY,
    slug TEXT UNIQUE,
    nome TEXT NOT NULL,
    descricao TEXT,
    embutido INTEGER NOT NULL DEFAULT 0,
    total_dias INTEGER NOT NULL DEFAULT 0,
    inicio TEXT,
    criado_em DATETIME DEFAULT CURRENT_TIMESTAMP
);
CREATE TABLE IF NOT EXISTS plano_itens (
    id INTEGER PRIMARY KEY,
    plano_id INTEGER NOT NULL REFERENCES planos_leitura(id) ON DELETE CASCADE,
    dia INTEGER NOT NULL,
    livro_id INTEGER NOT NULL REFERENCES livros(id),
    capitulo INTEGER NOT NULL,
    UNIQUE(plano_id, dia, livro_id, capitulo)
);
CREATE INDEX IF NOT EXISTS idx_plano_itens_plano_dia ON plano_itens(plano_id, dia);
CREATE TABLE IF NOT EXISTS plano_progresso (
    plano_id INTEGER NOT NULL REFERENCES planos_leitura(id) ON DELETE CASCADE,
    dia INTEGER NOT NULL,
    livro_id INTEGER NOT NULL REFERENCES livros(id),
    capitulo INTEGER NOT NULL,
    concluido_em DATETIME DEFAULT CURRENT_TIMESTAMP,
    PRIMARY KEY (plano_id, dia, livro_id, capitulo)
);
CREATE INDEX IF NOT EXISTS idx_plano_progresso_plano ON plano_progresso(plano_id);
"#;

#[derive(Debug, Clone, Copy)]
struct CapRef {
    livro_id: i64,
    capitulo: i32,
}

fn distribuir_capitulos(itens: &[CapRef], dias: i32) -> Vec<(i32, CapRef)> {
    let dias = dias.max(1);
    let total = itens.len();
    if total == 0 {
        return Vec::new();
    }
    itens
        .iter()
        .enumerate()
        .map(|(i, c)| {
            let dia = ((i * dias as usize) / total) as i32 + 1;
            (dia.min(dias), *c)
        })
        .collect()
}

fn capitulos_selecionados(conn: &Connection, where_sql: &str) -> Result<Vec<CapRef>> {
    let sql = format!("SELECT l.id, c.numero FROM livros l JOIN capitulos c ON c.livro_id = l.id WHERE 1=1 {where_sql} ORDER BY l.ordem, c.numero");
    let mut stmt = conn.prepare(&sql)?;
    let linhas = stmt.query_map([], |r| {
        Ok(CapRef {
            livro_id: r.get(0)?,
            capitulo: r.get(1)?,
        })
    })?;
    Ok(linhas.collect::<std::result::Result<Vec<_>, _>>()?)
}

fn migrar_v1_para_v2(conn: &Connection) -> Result<()> {
    if !coluna_existe(conn, "favoritos", "cor")? {
        conn.execute_batch("ALTER TABLE favoritos ADD COLUMN cor TEXT;")?;
    }
    conn.execute_batch(SCHEMA_V2_SQL)?;
    Ok(())
}

/// Schema v3 (#90): capítulos marcados como lidos pelo usuário.
const SCHEMA_V3_SQL: &str = r#"
CREATE TABLE IF NOT EXISTS capitulos_lidos (
    livro_id INTEGER NOT NULL REFERENCES livros(id) ON DELETE CASCADE,
    capitulo INTEGER NOT NULL,
    lido_em DATETIME DEFAULT CURRENT_TIMESTAMP,
    PRIMARY KEY (livro_id, capitulo)
);
"#;

fn migrar_v2_para_v3(conn: &Connection) -> Result<()> {
    conn.execute_batch(SCHEMA_V3_SQL)?;
    Ok(())
}

/// Schema v4 (#103/#105): tags de anotações e estado dos planos.
const SCHEMA_V4_SQL: &str = r#"
CREATE TABLE IF NOT EXISTS anotacao_tags (
    anotacao_id INTEGER NOT NULL REFERENCES anotacoes(id) ON DELETE CASCADE,
    tag_id INTEGER NOT NULL REFERENCES tags(id) ON DELETE CASCADE,
    PRIMARY KEY (anotacao_id, tag_id)
);
CREATE INDEX IF NOT EXISTS idx_anotacao_tags_tag ON anotacao_tags(tag_id);
"#;

/// Schema v5 (#108): marcadores por trecho do leitor.
const SCHEMA_V5_SQL: &str = r#"
CREATE TABLE IF NOT EXISTS marcadores_trecho (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    livro_id INTEGER NOT NULL REFERENCES livros(id),
    capitulo INTEGER NOT NULL,
    versiculo_inicio INTEGER NOT NULL,
    versiculo_fim INTEGER NOT NULL,
    cor TEXT,
    nota TEXT NOT NULL DEFAULT '',
    criado_em DATETIME DEFAULT CURRENT_TIMESTAMP,
    CHECK (versiculo_inicio >= 1 AND versiculo_fim >= versiculo_inicio)
);
CREATE INDEX IF NOT EXISTS idx_marcadores_trecho_capitulo
    ON marcadores_trecho(livro_id, capitulo);
"#;

fn migrar_v4_para_v5(conn: &Connection) -> Result<()> {
    conn.execute_batch(SCHEMA_V5_SQL)?;
    Ok(())
}

/// Schema v6 (#155): tempo de leitura agregado por dia.
const SCHEMA_V6_SQL: &str = r#"
CREATE TABLE IF NOT EXISTS tempo_leitura_dia (
    dia TEXT PRIMARY KEY,
    segundos INTEGER NOT NULL DEFAULT 0
);
"#;

fn migrar_v5_para_v6(conn: &Connection) -> Result<()> {
    conn.execute_batch(SCHEMA_V6_SQL)?;
    Ok(())
}

/// Schema v7 (#191): traduções opcionais importadas como pacote local.
const SCHEMA_V7_SQL: &str = r#"
CREATE TABLE IF NOT EXISTS traducoes (
    id INTEGER PRIMARY KEY,
    nome TEXT NOT NULL UNIQUE,
    criado_em DATETIME DEFAULT CURRENT_TIMESTAMP
);
CREATE TABLE IF NOT EXISTS versiculos_traducao (
    traducao_id INTEGER NOT NULL REFERENCES traducoes(id),
    livro_id INTEGER NOT NULL REFERENCES livros(id),
    capitulo INTEGER NOT NULL,
    numero INTEGER NOT NULL,
    texto TEXT NOT NULL,
    PRIMARY KEY (traducao_id, livro_id, capitulo, numero)
);
"#;

fn migrar_v6_para_v7(conn: &Connection) -> Result<()> {
    conn.execute_batch(SCHEMA_V7_SQL)?;
    Ok(())
}

fn migrar_v3_para_v4(conn: &Connection) -> Result<()> {
    conn.execute_batch(SCHEMA_V4_SQL)?;
    for (coluna, sql) in [
        (
            "pausado",
            "ALTER TABLE planos_leitura ADD COLUMN pausado INTEGER NOT NULL DEFAULT 0;",
        ),
        (
            "pausado_em",
            "ALTER TABLE planos_leitura ADD COLUMN pausado_em TEXT;",
        ),
        (
            "repetir",
            "ALTER TABLE planos_leitura ADD COLUMN repetir INTEGER NOT NULL DEFAULT 0;",
        ),
    ] {
        if !coluna_existe(conn, "planos_leitura", coluna)? {
            conn.execute_batch(sql)?;
        }
    }
    Ok(())
}

fn coluna_existe(conn: &Connection, tabela: &str, coluna: &str) -> Result<bool> {
    let mut stmt = conn.prepare(&format!("PRAGMA table_info({tabela})"))?;
    let mut linhas = stmt.query([])?;
    while let Some(linha) = linhas.next()? {
        let nome: String = linha.get(1)?;
        if nome == coluna {
            return Ok(true);
        }
    }
    Ok(false)
}

/// Restringe o arquivo do banco (e `-wal`/`-shm`) a `0600` no Unix (#158).
///
/// Anotações e histórico são dados pessoais; o `umask` padrão costuma deixar
/// banco e backups legíveis por qualquer usuário local da máquina.
#[cfg(unix)]
fn restringir_permissoes_banco(caminho: &Path) {
    use std::os::unix::fs::PermissionsExt;
    for sufixo in ["", "-wal", "-shm"] {
        let mut nome = caminho.as_os_str().to_os_string();
        nome.push(sufixo);
        let alvo = PathBuf::from(nome);
        if alvo.exists() {
            let _ = std::fs::set_permissions(&alvo, std::fs::Permissions::from_mode(0o600));
        }
    }
}

#[cfg(not(unix))]
fn restringir_permissoes_banco(_caminho: &Path) {}

fn hoje_iso() -> String {
    Local::now().format("%Y-%m-%d").to_string()
}
fn agora_iso_local() -> String {
    Local::now().format("%Y-%m-%d %H:%M:%S").to_string()
}
fn parse_data(s: &str) -> Option<NaiveDate> {
    let dia = s.get(0..10).unwrap_or(s);
    NaiveDate::parse_from_str(dia, "%Y-%m-%d").ok()
}

fn plano_leitura_de(r: &rusqlite::Row<'_>) -> rusqlite::Result<PlanoLeitura> {
    Ok(PlanoLeitura {
        id: r.get(0)?,
        slug: r.get(1)?,
        nome: r.get(2)?,
        descricao: r.get(3)?,
        embutido: r.get::<_, i64>(4)? != 0,
        total_dias: r.get(5)?,
        inicio: r.get(6)?,
        criado_em: r.get(7)?,
    })
}
fn plano_item_de(r: &rusqlite::Row<'_>) -> rusqlite::Result<PlanoItem> {
    Ok(PlanoItem {
        plano_id: r.get(0)?,
        dia: r.get(1)?,
        livro_id: r.get(2)?,
        capitulo: r.get(3)?,
        livro_nome: r.get(4)?,
        abreviacao: r.get(5)?,
        concluido: r.get::<_, i64>(6)? != 0,
    })
}
fn ordem_sql_favoritos(ordem: OrdenarFavoritos) -> &'static str {
    match ordem {
        OrdenarFavoritos::Recente => "f.criado_em DESC, f.id DESC",
        OrdenarFavoritos::Antigo => "f.criado_em ASC, f.id ASC",
        OrdenarFavoritos::Cor => "f.cor IS NULL, f.cor ASC, l.ordem, v.capitulo, v.numero, f.id",
        OrdenarFavoritos::Tag => "(SELECT MIN(t.nome) FROM favorito_tags ft JOIN tags t ON t.id = ft.tag_id WHERE ft.favorito_id = f.id) IS NULL, (SELECT MIN(t.nome) FROM favorito_tags ft JOIN tags t ON t.id = ft.tag_id WHERE ft.favorito_id = f.id) ASC, l.ordem, v.capitulo, v.numero, f.id",
        OrdenarFavoritos::Referencia => "l.ordem, v.capitulo, v.numero, f.id",
    }
}

fn semear_planos_embutidos(conn: &Connection) -> Result<()> {
    let total_livros: i64 = conn.query_row("SELECT COUNT(*) FROM livros", [], |r| r.get(0))?;
    if total_livros == 0 {
        return Ok(());
    }
    let todos = capitulos_selecionados(conn, "")?;
    let at = capitulos_selecionados(conn, "AND l.testamento = 'Antigo'")?;
    let nt = capitulos_selecionados(conn, "AND l.testamento = 'Novo'")?;
    let sp = capitulos_selecionados(conn, "AND l.abreviacao IN ('Sl','Pv')")?;

    struct Plano {
        slug: &'static str,
        nome: &'static str,
        descricao: &'static str,
        total_dias: i32,
        itens: Vec<(i32, CapRef)>,
    }
    let mut planos = Vec::new();
    planos.push(Plano {
        slug: "biblia-1-ano",
        nome: "Bíblia em 1 ano",
        descricao: "Leitura de toda a Bíblia em 365 dias.",
        total_dias: 365,
        itens: distribuir_capitulos(&todos, 365),
    });
    planos.push(Plano {
        slug: "nt-90-dias",
        nome: "Novo Testamento em 90 dias",
        descricao: "Leitura do Novo Testamento em 90 dias.",
        total_dias: 90,
        itens: distribuir_capitulos(&nt, 90),
    });
    planos.push(Plano {
        slug: "salmos-proverbios",
        nome: "Salmos e Provérbios",
        descricao: "Salmos e Provérbios em 30 dias.",
        total_dias: 30,
        itens: distribuir_capitulos(&sp, 30),
    });
    let mut paralelo = distribuir_capitulos(&at, 365);
    paralelo.extend(distribuir_capitulos(&nt, 365));
    planos.push(Plano {
        slug: "at-nt",
        nome: "Antigo e Novo Testamento (paralelo)",
        descricao: "AT e NT em paralelo em 365 dias.",
        total_dias: 365,
        itens: paralelo,
    });

    for p in &planos {
        conn.execute("INSERT OR IGNORE INTO planos_leitura (slug, nome, descricao, embutido, total_dias, inicio) VALUES (?1,?2,?3,1,?4,?5)", params![p.slug, p.nome, p.descricao, p.total_dias, hoje_iso()])?;
        let plano_id: i64 = conn.query_row(
            "SELECT id FROM planos_leitura WHERE slug = ?1",
            params![p.slug],
            |r| r.get(0),
        )?;
        for (dia, cap) in &p.itens {
            conn.execute("INSERT OR IGNORE INTO plano_itens (plano_id, dia, livro_id, capitulo) VALUES (?1,?2,?3,?4)", params![plano_id, dia, cap.livro_id, cap.capitulo])?;
        }
    }
    Ok(())
}
