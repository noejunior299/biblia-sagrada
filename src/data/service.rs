//! Serviço canônico SQLite (`SqliteBibliaService`).
//!
//! - Schema e PRAGMAs conforme `docs/rust-migration-spec.md`.
//! - FTS5 externo (`content='versiculos'`) com triggers de insert/update/delete.
//!   O comando `rebuild` do FTS5 não funciona com este schema (as colunas
//!   `livro_nome`/`capitulo`/`numero` não existem em `versiculos`), por isso a
//!   reindexação é feita com um `INSERT ... SELECT` pelos mesmos valores dos
//!   triggers; em uma instalação nova os próprios triggers indexam a importação.
//! - Se o SQLite foi compilado sem FTS5, a busca cai para `LIKE` automaticamente.
//! - A importação do KJA.json só acontece quando `COUNT(versiculos) = 0`,
//!   preservando favoritos, anotações e histórico do usuário.

use std::collections::HashMap;
use std::path::Path;

use chrono::{Datelike, Local};
use rusqlite::{params, Connection, OptionalExtension};

use crate::data::models::{
    Anotacao, BibliaError, Configuracoes, Estatisticas, FamiliaFonte, Favorito, Historico,
    HistoricoVersiculo, Livro, Result, ResultadoBusca, TamanhoFonte, Tema, Testamento, Versiculo,
};
use crate::data::seed::{self, VersiculoSeed};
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

const FTS_SQL: &str = r#"
CREATE VIRTUAL TABLE IF NOT EXISTS versiculos_fts USING fts5(
    livro_nome, capitulo, numero, texto,
    content='versiculos', content_rowid='id',
    tokenize='unicode61 remove_diacritics 2'
);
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

/// Serviço de dados com uma conexão SQLite própria.
pub struct SqliteBibliaService {
    conn: Connection,
    fts: bool,
}

impl SqliteBibliaService {
    /// Abre (ou cria) `dirs::data_local_dir()/biblia-sagrada/biblia.db`.
    pub fn open() -> Result<Self> {
        let diretorio = dirs::data_local_dir()
            .ok_or_else(|| BibliaError::Outro("diretório local de dados indisponível".into()))?
            .join("biblia-sagrada");
        std::fs::create_dir_all(&diretorio)?;
        Self::open_path(&diretorio.join("biblia.db"))
    }

    /// Abre um banco em arquivo arbitrário (útil em testes e migrações).
    pub fn open_path(caminho: &Path) -> Result<Self> {
        Self::inicializar(Connection::open(caminho)?)
    }

    /// Banco em memória, com o mesmo schema/seed; usado pelos testes.
    pub fn open_in_memory() -> Result<Self> {
        Self::inicializar(Connection::open_in_memory()?)
    }

    fn inicializar(conn: Connection) -> Result<Self> {
        conn.execute_batch(
            "PRAGMA journal_mode=WAL; PRAGMA synchronous=NORMAL; \
             PRAGMA busy_timeout=30000; PRAGMA foreign_keys=ON;",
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
        if fts && conn.execute_batch(FTS_SQL).is_err() {
            // SQLite sem FTS5: a busca usa o fallback LIKE.
            fts = false;
        }

        if importar {
            importar_kja(&conn)?;
        }

        if fts && !importar {
            // Reindexa apenas se o índice estiver vazio (banco migrado de versão antiga).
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
        }

        let versao: i32 = conn.query_row("PRAGMA user_version", [], |r| r.get(0))?;
        if versao < 1 {
            conn.execute_batch("PRAGMA user_version = 1;")?;
        }

        Ok(Self { conn, fts })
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

    /// FTS5 com MATCH sanitizado; filtros opcionais e limite de 100 resultados.
    pub fn buscar(
        &self,
        termo: &str,
        livro_id: Option<i64>,
        testamento: Option<Testamento>,
        exata: bool,
    ) -> Result<Vec<ResultadoBusca>> {
        let consulta = match consulta_fts(termo, exata) {
            Some(c) => c,
            None => return Ok(Vec::new()),
        };

        let mut sql = format!(
            "SELECT {COLUNAS_BUSCA} FROM versiculos_fts \
             JOIN versiculos v ON versiculos_fts.rowid = v.id \
             JOIN livros l ON v.livro_id = l.id \
             WHERE versiculos_fts MATCH ?"
        );
        // Valores dos filtros são i64/enums — seguros para interpolação.
        if let Some(id) = livro_id {
            sql.push_str(&format!(" AND v.livro_id = {id}"));
        }
        if let Some(t) = testamento {
            sql.push_str(&format!(" AND l.testamento = '{}'", t.as_str()));
        }
        sql.push_str(" ORDER BY l.ordem, v.capitulo, v.numero LIMIT 100");

        if self.fts {
            if let Ok(resultados) = self.executar_busca(&sql, Some(&consulta)) {
                return Ok(resultados);
            }
        }
        self.buscar_like(termo, livro_id, testamento, exata)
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

    /// Fallback quando FTS5 não está disponível ou a consulta MATCH falha.
    fn buscar_like(
        &self,
        termo: &str,
        livro_id: Option<i64>,
        testamento: Option<Testamento>,
        exata: bool,
    ) -> Result<Vec<ResultadoBusca>> {
        let partes: Vec<String> = if exata {
            let t = termo.trim();
            if t.is_empty() {
                return Ok(Vec::new());
            }
            vec![t.to_string()]
        } else {
            palavras(termo)
        };
        if partes.is_empty() {
            return Ok(Vec::new());
        }

        let mut sql = format!(
            "SELECT {COLUNAS_BUSCA} FROM versiculos v \
             JOIN livros l ON v.livro_id = l.id WHERE 1=1"
        );
        for parte in &partes {
            let padrao = literal_sql(&format!("%{}%", escapar_like(parte)));
            sql.push_str(&format!(" AND v.texto LIKE {padrao} ESCAPE '\\'"));
        }
        if let Some(id) = livro_id {
            sql.push_str(&format!(" AND v.livro_id = {id}"));
        }
        if let Some(t) = testamento {
            sql.push_str(&format!(" AND l.testamento = '{}'", t.as_str()));
        }
        sql.push_str(" ORDER BY l.ordem, v.capitulo, v.numero LIMIT 100");
        self.executar_busca(&sql, None)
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
    pub fn registrar_versiculo(&self, versiculo_id: i64) -> Result<()> {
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

    /// Busca por referência (ex.: `Gn 5,2`, `Gênesis capítulo 5 versículo 2`).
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
        if numeros.len() < 2 || numeros[0] <= 0 || numeros[1] <= 0 {
            return Ok(Vec::new());
        }
        let (capitulo, numero) = (numeros[0], numeros[1]);

        // Valores são i32/i64 obtidos do próprio banco/parser: seguros na SQL.
        let sql = format!(
            "SELECT {COLUNAS_BUSCA} FROM versiculos v \
             JOIN livros l ON v.livro_id = l.id \
             WHERE v.livro_id = {livro_id} AND v.capitulo = {capitulo} AND v.numero = {numero} \
             ORDER BY l.ordem, v.capitulo, v.numero LIMIT 10"
        );
        self.executar_busca(&sql, None)
    }

    /// Versículo determinístico do dia: `diaDoAno % total`, um único algoritmo.
    pub fn versiculo_dia(&self) -> Result<Option<(Versiculo, String)>> {
        let total: i64 = self
            .conn
            .query_row("SELECT COUNT(*) FROM versiculos", [], |r| r.get(0))?;
        if total == 0 {
            return Ok(None);
        }
        let dia_do_ano = Local::now().ordinal() as i64; // 1..=366
        let indice = dia_do_ano % total;
        self.conn
            .query_row(
                "SELECT v.id, v.livro_id, v.capitulo, v.numero, v.texto, l.nome \
                 FROM versiculos v JOIN livros l ON v.livro_id = l.id \
                 ORDER BY v.id LIMIT 1 OFFSET ?1",
                params![indice],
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
        if let Some(v) = valores.get("versao_biblia") {
            cfg.versao_biblia = v.clone();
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

    /// Exporta favoritos, anotações e configurações como JSON legível.
    pub fn exportar(&self, caminho: &Path) -> Result<()> {
        use serde_json::{json, Value};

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
        let cfg = self.configuracoes()?;
        let documento = json!({
            "favoritos": favoritos,
            "anotacoes": anotacoes,
            "configuracoes": {
                "tema": tema_para_str(cfg.tema),
                "tamanho_fonte": tamanho_para_str(cfg.tamanho_fonte),
                "familia_fonte": familia_para_str(cfg.familia_fonte),
                "mostrar_numeros": cfg.mostrar_numeros,
                "versao_biblia": cfg.versao_biblia,
            },
        });
        let conteudo = serde_json::to_string_pretty(&documento)?;
        std::fs::write(caminho, conteudo)?;
        Ok(())
    }
}

// ---------------------------------------------------------------------------
// Auxiliares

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
    let escapadas: Vec<String> = partes.iter().map(|p| p.replace('"', "\"\"")).collect();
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
        assert!(resultados.len() <= 100);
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
        let esperado = (chrono::Local::now().ordinal() as i64) % 31_102;
        assert_eq!(v.id, esperado + 1);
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
    fn busca_por_referencia_invalida() {
        let s = servico();
        for termo in [
            "", "xyz 1:1", "Gn 5", "Gn 999:1", "Gn 1:999", "cap. 5", "v. 2", "123",
        ] {
            assert!(
                s.buscar_por_referencia(termo).unwrap().is_empty(),
                "termo: {termo}"
            );
        }
    }
}
