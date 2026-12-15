//! Backup seguro de bancos SQLite em modo WAL (#51).
//!
//! Módulo **autocontido**: não altera `service.rs` nem `app.rs`. A integração
//! exata (`fazer_backup_automatico` delegando a [`fazer_backup`], nova ação
//! `restaurar_backup` com confirmação + listagem na UI) está em
//! `docs/proposta-51-62.md`.
//!
//! Garantias da issue #51:
//!
//! - **Não usa `fs::copy`** no banco vivo. A cópia é feita por
//!   `VACUUM INTO` ([`EstrategiaBackup::VacuumInto`], padrão) **ou**
//!   `rusqlite::backup::Backup` ([`EstrategiaBackup::RusqliteBackup`]); ambos
//!   produzem snapshot consistente já com o `-wal` aplicado.
//! - **Checkpoint correto**: `PRAGMA wal_checkpoint(TRUNCATE)` antes de copiar.
//! - **Temp + rename atômico**: grava `*.tmp`, verifica integridade e só então
//!   renomeia; em erro remove o temp e **não toca no backup anterior**.
//! - **Integridade**: reabre o backup gerado e exige `PRAGMA integrity_check`
//!   == `ok`.
//! - **Timestamp**: nome `biblia-YYYY-MM-DD_HH-MM-SS.mmm.db` (ordenável; não
//!   sobrescreve mais uma vez por dia).
//! - **Rotação**: mantém os `retencao` backups mais novos (`biblia-*.db`),
//!   removendo antigos só depois de o novo backup estar íntegro no lugar; a
//!   rotação preserva backups íntegros.
//! - **Restauração**: [`listar_backups`] + [`validar_backup`] +
//!   [`restaurar_backup`]. **Confirmação do usuário é responsabilidade do
//!   chamador (UI)**; este módulo nunca restaura sem ser chamado.
//!
//! Respeita `unsafe_code = "deny"`; nada aqui usa `unsafe`.

// Módulo de referência a ser ligado em `service.rs`/`app.rs` por outro agente
// (ver `docs/proposta-51-62.md`). `dead_code` silenciado para manter
// `cargo clippy --all-targets -- -D warnings` verde mesmo sem os chamadores.
#![allow(dead_code)]

use std::ffi::OsStr;
use std::fs;
use std::path::{Path, PathBuf};

use chrono::Local;
use rusqlite::params;
use rusqlite::Connection;

use crate::data::models::{BibliaError, Result};

/// Prefixo dos arquivos de backup gerados (`biblia-*.db`).
pub const PREFIXO_BACKUP: &str = "biblia-";
/// Extensão dos arquivos de backup.
pub const EXTENSAO_BACKUP: &str = "db";
/// Sufixo temporário usado durante a gravação atômica.
pub const SUFIXO_TEMP: &str = "tmp";
/// Quantidade padrão de backups preservados pela rotação (#51).
pub const RETENCAO_BACKUPS: usize = 7;
/// Formato de timestamp no nome (ordenável lexicograficamente).
pub const FORMATO_TIMESTAMP: &str = "%Y-%m-%d_%H-%M-%S%.3f";

/// Estratégia de cópia usada por [`fazer_backup_com`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum EstrategiaBackup {
    /// `VACUUM INTO` (padrão; snapshot consistente; `-wal` aplicado).
    #[default]
    VacuumInto,
    /// `rusqlite::backup::Backup` (cópia página a página; `-wal` aplicado).
    RusqliteBackup,
}

// ---------------------------------------------------------------------------
// PRAGMAs

/// `PRAGMA wal_checkpoint(TRUNCATE)` (#43/#51): consolida o `-wal` no banco
/// principal e trunca o `-wal`, sem alterar `synchronous`.
///
/// Não pode rodar dentro de uma transação; chamar `fazer_backup` fora de
/// qualquer `Transaction`. Em bancos não-WAL o PRAGMA é inofensivo.
pub fn checkpoint_truncate(conn: &Connection) -> Result<()> {
    conn.execute_batch("PRAGMA wal_checkpoint(TRUNCATE);")?;
    Ok(())
}

/// Executa `PRAGMA integrity_check`, devolvendo todas as linhas (uma única
/// `ok` quando íntegro).
pub fn integrity_check(conn: &Connection) -> Result<Vec<String>> {
    let mut stmt = conn.prepare("PRAGMA integrity_check")?;
    let linhas = stmt
        .query_map([], |r| r.get::<_, String>(0))?
        .collect::<std::result::Result<Vec<_>, _>>()?;
    Ok(linhas)
}

/// `PRAGMA integrity_check` == `ok`. Reabre o arquivo numa conexão nova e
/// somente-leitura, não confiando no estado em memória de quem escreveu.
pub fn integridade_ok(caminho: &Path) -> Result<()> {
    let conn = Connection::open_with_flags(caminho, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY)?;
    let linhas = integrity_check(&conn)?;
    if linhas.len() == 1 && linhas[0] == "ok" {
        Ok(())
    } else {
        Err(BibliaError::Outro(format!(
            "PRAGMA integrity_check falhou em {}: {}",
            caminho.display(),
            linhas.join("; ")
        )))
    }
}

// ---------------------------------------------------------------------------
// Backup

/// Backup íntegro de `conn` em `backups_dir`, timestamp + rotação (#51),
/// estratégia `VACUUM INTO`. Devolve o caminho final.
pub fn fazer_backup(conn: &Connection, backups_dir: &Path, retencao: usize) -> Result<PathBuf> {
    fazer_backup_com(conn, backups_dir, retencao, EstrategiaBackup::VacuumInto)
}

/// Como [`fazer_backup`], escolhendo a estratégia de cópia.
///
/// Passos: checkpoint TRUNCATE → `VACUUM INTO`/`Backup` para `*.tmp` →
/// `PRAGMA integrity_check` no temporário → rename atômico → rotação. Em
/// qualquer erro o temp é removido e o backup anterior permanece intacto.
pub fn fazer_backup_com(
    conn: &Connection,
    backups_dir: &Path,
    retencao: usize,
    estrategia: EstrategiaBackup,
) -> Result<PathBuf> {
    // 1) Checkpoint correto antes de copiar (#51): aplica o `-wal`.
    checkpoint_truncate(conn)?;
    fs::create_dir_all(backups_dir)?;

    // 2) Nome com timestamp, ordenável, único (não sobrescreve por dia).
    let nome = format!(
        "{PREFIXO_BACKUP}{}.{EXTENSAO_BACKUP}",
        Local::now().format(FORMATO_TIMESTAMP)
    );
    let destino = backups_dir.join(&nome);
    let temp = temp_de(&destino);
    let _ = fs::remove_file(&temp); // limpa temp stale de execução interrompida

    // 3) Snapshot → 4) integridade → 5) rename atômico. Em erro, remove temp
    //    e NÃO corrompe backup anterior.
    let resultado = (|| -> Result<()> {
        match estrategia {
            EstrategiaBackup::VacuumInto => vacuum_into(conn, &temp)?,
            EstrategiaBackup::RusqliteBackup => rusqlite_backup(conn, &temp)?,
        }
        integridade_ok(&temp)?; // abrir backup + integrity_check == ok (#51)
        restringir_0600(&temp); // #158: backup é dado pessoal
        fs::rename(&temp, &destino)?; // atômico, mesmo filesystem
        Ok(())
    })();

    if let Err(e) = resultado {
        let _ = fs::remove_file(&temp);
        return Err(e);
    }

    // 6) Rotação só depois de o novo backup estar íntegro no lugar (#51).
    rotacionar(backups_dir, retencao)?;
    Ok(destino)
}

/// Restringe o arquivo a `0600` no Unix (#158); no-op fora do Unix.
#[cfg(unix)]
fn restringir_0600(caminho: &Path) {
    use std::os::unix::fs::PermissionsExt;
    if caminho.exists() {
        let _ = fs::set_permissions(caminho, fs::Permissions::from_mode(0o600));
    }
}

#[cfg(not(unix))]
fn restringir_0600(_caminho: &Path) {}

/// `VACUUM INTO <temp>`: snapshot consistente, `-wal` aplicado, sem `fs::copy`.
/// O `temp` **não pode existir**; o chamador o remove antes.
fn vacuum_into(conn: &Connection, temp: &Path) -> Result<()> {
    // `VACUUM INTO` não pode rodar dentro de transação. O nome é passado como
    // parâmetro ligado (não interpolado). SQLite: alvo é uma expressão.
    conn.execute(
        "VACUUM INTO ?1",
        params![temp.to_string_lossy().into_owned()],
    )?;
    Ok(())
}

/// `rusqlite::backup::Backup` (#51, alternativa à `VACUUM INTO`): cópia página
/// a página da origem viva para conexão nova no `temp`, aplicando o WAL.
fn rusqlite_backup(conn: &Connection, temp: &Path) -> Result<()> {
    let mut destino = Connection::open(temp)?;
    {
        let backup = rusqlite::backup::Backup::new(conn, &mut destino)?;
        backup.run_to_completion(5, std::time::Duration::from_millis(250), None)?;
    } // drop(backup) libera empréstimos antes de fechar `destino`
    drop(destino); // fecha antes do rename
    Ok(())
}

/// Caminho temporário ao lado do destino (mesmo filesystem → rename atômico).
fn temp_de(destino: &Path) -> PathBuf {
    let mut nome = destino.as_os_str().to_os_string();
    nome.push(format!(".{SUFIXO_TEMP}"));
    PathBuf::from(nome)
}

// ---------------------------------------------------------------------------
// Rotação + listagem

/// `true` se `nome` casa `biblia-*.db` e não é temp.
fn eh_backup(nome: &OsStr) -> bool {
    let s = nome.to_string_lossy();
    s.starts_with(PREFIXO_BACKUP)
        && s.ends_with(&format!(".{EXTENSAO_BACKUP}"))
        && !s.ends_with(&format!(".{SUFIXO_TEMP}"))
}

/// Lista `biblia-*.db` em `dir`, ordenado do mais antigo ao mais novo (o
/// timestamp no nome ordena lexicograficamente). `[]` se o diretório não
/// existe. É a **listagem** para a ação "Restaurar backup" (#51).
pub fn listar_backups(dir: &Path) -> Result<Vec<PathBuf>> {
    let mut backups: Vec<PathBuf> = match fs::read_dir(dir) {
        Ok(rd) => rd
            .filter_map(std::result::Result::ok)
            .filter(|e| eh_backup(&e.file_name()))
            .map(|e| e.path())
            .collect(),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(e) => return Err(BibliaError::Io(e)),
    };
    backups.sort();
    Ok(backups)
}

/// Mantém os `retencao` backups mais novos; remove os antigos (best-effort).
fn rotacionar(dir: &Path, retencao: usize) -> Result<()> {
    let backups = listar_backups(dir)?;
    let excesso = backups.len().saturating_sub(retencao.max(1));
    for antigo in backups.into_iter().take(excesso) {
        let _ = fs::remove_file(antigo);
    }
    Ok(())
}

// ---------------------------------------------------------------------------
// Restauração (#51)

/// `backup` existe + `PRAGMA integrity_check` == `ok`. Para a confirmação da
/// UI antes de restaurar. Não modifica nada.
pub fn validar_backup(backup: &Path) -> Result<()> {
    if !backup.is_file() {
        return Err(BibliaError::Outro(format!(
            "backup inexistente: {}",
            backup.display()
        )));
    }
    integridade_ok(backup)
}

/// Restaura `backup` sobre `db_path` (#51).
///
/// **Pré-condições do chamador:** todas as conexões SQLite em `db_path`
/// fechadas; **confirmação do usuário** já obtida na UI (listagem via
/// [`listar_backups`] + [`validar_backup`]).
///
/// Passos: `PRAGMA integrity_check` no backup → temp + rename atômico sobre
/// `db_path` → remoção de `-wal`/`-shm` órfãos → `integrity_check` no banco
/// restaurado. Em erro antes do rename, `db_path` não é tocado; o temp é
/// removido; o arquivo de `backup` **não é apagado**.
pub fn restaurar_backup(backup: &Path, db_path: &Path) -> Result<()> {
    validar_backup(backup)?; // só restaurar backup íntegro

    let dir = db_path.parent().unwrap_or_else(|| Path::new("."));
    fs::create_dir_all(dir)?;
    let temp = temp_de(db_path);
    let _ = fs::remove_file(&temp);

    let resultado = (|| -> Result<()> {
        fs::copy(backup, &temp)?; // temp, não o banco vivo (#51)
        integridade_ok(&temp)?;
        fs::rename(&temp, db_path)?; // atômico
        let _ = fs::remove_file(orfao(db_path, "-wal")); // `-wal` órfão
        let _ = fs::remove_file(orfao(db_path, "-shm")); // `-shm` órfão
        Ok(())
    })();

    if let Err(e) = resultado {
        let _ = fs::remove_file(&temp);
        return Err(e);
    }
    integridade_ok(db_path) // confirmar banco restaurado
}

/// Caminho do irmão `-wal`/`-shm` de `db`.
fn orfao(db: &Path, sufixo: &str) -> PathBuf {
    let mut nome = db.as_os_str().to_os_string();
    nome.push(sufixo);
    PathBuf::from(nome)
}

// ---------------------------------------------------------------------------
// Testes (#51). Não tocam `service.rs`/`app.rs`.

#[cfg(test)]
mod tests {
    use super::*;

    struct TempDir(PathBuf);
    impl TempDir {
        fn novo(rotulo: &str) -> Self {
            let p = std::env::temp_dir().join(format!(
                "biblia-backup-test-{}-{}-{}",
                rotulo,
                std::process::id(),
                Local::now().timestamp_nanos_opt().unwrap_or(0)
            ));
            fs::create_dir_all(&p).unwrap();
            TempDir(p)
        }
        fn path(&self) -> &Path {
            &self.0
        }
    }
    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    /// Banco WAL `dir/biblia.db`, tabela `t`, `n` linhas. Conexão + caminho.
    fn banco_wal(dir: &Path, n: i64) -> (Connection, PathBuf) {
        fs::create_dir_all(dir).unwrap();
        let caminho = dir.join("biblia.db");
        let conn = Connection::open(&caminho).unwrap();
        conn.execute_batch(
            "PRAGMA journal_mode=WAL; PRAGMA synchronous=NORMAL; \
             CREATE TABLE t (id INTEGER PRIMARY KEY, txt TEXT NOT NULL);",
        )
        .unwrap();
        for i in 0..n {
            conn.execute(
                "INSERT INTO t (id, txt) VALUES (?1, ?2)",
                params![i, format!("linha {i}")],
            )
            .unwrap();
        }
        (conn, caminho)
    }

    fn contagem(caminho: &Path) -> i64 {
        let conn = Connection::open_with_flags(caminho, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY)
            .unwrap();
        conn.query_row("SELECT COUNT(*) FROM t", [], |r| r.get(0))
            .unwrap()
    }

    #[test]
    fn backup_wal_integro_nao_usa_fs_copy() {
        let tmp = TempDir::novo("wal");
        let (conn, _db) = banco_wal(tmp.path(), 50);
        let backups = tmp.path().join("backups");

        let dest = fazer_backup(&conn, &backups, RETENCAO_BACKUPS).unwrap();

        assert!(dest.is_file());
        let nome = dest.file_name().unwrap().to_string_lossy().to_string();
        assert!(nome.starts_with(PREFIXO_BACKUP), "nome={nome}");
        assert!(
            nome.ends_with(&format!(".{EXTENSAO_BACKUP}")),
            "nome={nome}"
        );
        integridade_ok(&dest).unwrap(); // PRAGMA integrity_check == ok (#51)
        assert_eq!(contagem(&dest), 50); // WAL aplicado; nada perdido
        assert!(!temp_de(&dest).exists()); // sem temp para trás
    }

    #[test]
    fn dados_recem_gravados_em_wal_entram_no_backup() {
        // Issue #51: "Teste com dados ainda em WAL".
        let tmp = TempDir::novo("wal-fresco");
        let (conn, _db) = banco_wal(tmp.path(), 0);
        for i in 0..500 {
            // grava MUITO e NÃO faz checkpoint manual: pode estar só no -wal
            conn.execute("INSERT INTO t (id, txt) VALUES (?1, ?2)", params![i, "x"])
                .unwrap();
        }
        let dest = fazer_backup(&conn, &tmp.path().join("backups"), RETENCAO_BACKUPS).unwrap();
        assert_eq!(contagem(&dest), 500);
        integridade_ok(&dest).unwrap();
    }

    #[test]
    fn rusqlite_backup_api_tambem_produz_backup_integro() {
        let tmp = TempDir::novo("api-backup");
        let (conn, _db) = banco_wal(tmp.path(), 25);
        let dest = fazer_backup_com(
            &conn,
            &tmp.path().join("backups"),
            RETENCAO_BACKUPS,
            EstrategiaBackup::RusqliteBackup,
        )
        .unwrap();
        integridade_ok(&dest).unwrap();
        assert_eq!(contagem(&dest), 25);
        assert!(!temp_de(&dest).exists());
    }

    #[test]
    fn falha_nao_corrompe_backup_anterior() {
        // Issue #51: "falha não corrompe backup anterior".
        let tmp = TempDir::novo("falha");
        let (conn, _db) = banco_wal(tmp.path(), 10);
        let backups = tmp.path().join("backups");
        let anterior = fazer_backup(&conn, &backups, RETENCAO_BACKUPS).unwrap();
        let bytes_anteriores = fs::read(&anterior).unwrap();
        drop(conn);

        // backups_dir aponta para um ARQUIVO, não diretório → erro antes de tocar `anterior`.
        let arquivo = tmp.path().join("nao-e-dir");
        fs::write(&arquivo, b"x").unwrap();
        let (conn2, _db2) = banco_wal(&tmp.path().join("sub2"), 10);
        let r = fazer_backup(&conn2, &arquivo, RETENCAO_BACKUPS);
        assert!(r.is_err());

        assert_eq!(fs::read(&anterior).unwrap(), bytes_anteriores); // intacto byte a byte
        integridade_ok(&anterior).unwrap();
    }

    #[test]
    fn nao_deixa_temp_orfao() {
        let tmp = TempDir::novo("temp");
        let (conn, _db) = banco_wal(tmp.path(), 5);
        let backups = tmp.path().join("backups");
        let dest = fazer_backup(&conn, &backups, RETENCAO_BACKUPS).unwrap();
        assert!(!temp_de(&dest).exists());
        let tmps = fs::read_dir(&backups)
            .unwrap()
            .filter_map(|e| e.ok())
            .filter(|e| {
                e.file_name()
                    .to_string_lossy()
                    .ends_with(&format!(".{SUFIXO_TEMP}"))
            })
            .count();
        assert_eq!(tmps, 0);
    }

    #[test]
    fn timestamp_no_nome_e_ordenavel() {
        let tmp = TempDir::novo("nome");
        let (conn, _db) = banco_wal(tmp.path(), 1);
        let dest = fazer_backup(&conn, &tmp.path().join("backups"), RETENCAO_BACKUPS).unwrap();
        let nome = dest.file_name().unwrap().to_string_lossy().to_string();
        let meio = &nome[PREFIXO_BACKUP.len()..nome.len() - EXTENSAO_BACKUP.len() - 1];
        // biblia-YYYY-MM-DD_HH-MM-SS.mmm.db
        assert_eq!(meio.len(), "2026-12-03_06-24-00.000".len(), "nome={nome}");
        assert_eq!(meio.chars().nth(4), Some('-'));
        assert_eq!(meio.chars().nth(10), Some('_'));
    }

    #[test]
    fn rotacao_preserva_os_mais_novos_e_integros() {
        let tmp = TempDir::novo("rotacao");
        let (conn, _db) = banco_wal(tmp.path(), 3);
        let backups = tmp.path().join("backups");
        fs::create_dir_all(&backups).unwrap();

        // 10 backups íntegros sintéticos, nomes ordenáveis (timestamps antigos).
        let semente = tmp.path().join("semente.db");
        {
            let c = Connection::open(&semente).unwrap();
            c.execute_batch("CREATE TABLE t (id INTEGER); INSERT INTO t VALUES (1);")
                .unwrap();
        }
        for i in 0..10 {
            let nome = format!("{PREFIXO_BACKUP}2026-01-01_00-00-{i:02}.000.{EXTENSAO_BACKUP}");
            fs::copy(&semente, backups.join(nome)).unwrap();
        }
        // temp não conta como backup.
        fs::write(
            backups.join(format!(
                "{PREFIXO_BACKUP}zzz.{EXTENSAO_BACKUP}.{SUFIXO_TEMP}"
            )),
            b"x",
        )
        .unwrap();

        let retencao = 7;
        let novo = fazer_backup(&conn, &backups, retencao).unwrap();

        let restantes = listar_backups(&backups).unwrap();
        assert_eq!(restantes.len(), retencao);
        assert!(restantes.windows(2).all(|w| w[0] <= w[1])); // ordenado
        for b in &restantes {
            integridade_ok(b).unwrap(); // rotação preserva íntegro
        }
        assert!(restantes.contains(&novo)); // novo (mais novo) preservado
    }

    #[test]
    fn listar_backups_ignora_temp_e_outros() {
        let tmp = TempDir::novo("listar");
        let backups = tmp.path().join("backups");
        fs::create_dir_all(&backups).unwrap();
        fs::write(backups.join("biblia-2026-01-01_00-00-00.000.db"), b"").unwrap();
        fs::write(backups.join("biblia-2026-01-01_00-00-00.000.db.tmp"), b"").unwrap();
        fs::write(backups.join("outro.txt"), b"").unwrap();
        fs::write(backups.join("biblia-x.txt"), b"").unwrap();
        assert_eq!(listar_backups(&backups).unwrap().len(), 1);
        assert!(listar_backups(&tmp.path().join("nao-existe"))
            .unwrap()
            .is_empty());
    }

    #[test]
    fn restaurar_backup_repoe_dados_e_mantem_backup() {
        let tmp = TempDir::novo("restaurar");
        let (conn, db) = banco_wal(tmp.path(), 10);
        let dest = fazer_backup(&conn, &tmp.path().join("backups"), RETENCAO_BACKUPS).unwrap();

        conn.execute("DELETE FROM t", []).unwrap();
        assert_eq!(contagem(&db), 0);
        drop(conn); // chamador fecha conexões antes de restaurar

        restaurar_backup(&dest, &db).unwrap(); // confirmação na UI pelo chamador
        assert_eq!(contagem(&db), 10);
        integridade_ok(&db).unwrap();
        assert!(dest.is_file()); // backup de origem não é apagado
        assert!(!orfao(&db, "-wal").exists()); // sem -wal órfão
    }

    #[test]
    fn restaurar_backup_recusa_backup_invalido_e_nao_toca_banco_vivo() {
        let tmp = TempDir::novo("restaurar-invalido");
        let (conn, db) = banco_wal(tmp.path(), 5);
        let dest = fazer_backup(&conn, &tmp.path().join("backups"), RETENCAO_BACKUPS).unwrap();
        drop(conn);

        let bytes_antes = fs::read(&db).unwrap();
        fs::write(&dest, b"nao eh sqlite").unwrap(); // corrompe o backup
        let r = restaurar_backup(&dest, &db);
        assert!(r.is_err());
        assert_eq!(fs::read(&db).unwrap(), bytes_antes); // falhou antes do rename
    }

    #[test]
    fn validar_backup_recusa_inexistente_e_corrompido() {
        let tmp = TempDir::novo("validar");
        assert!(validar_backup(&tmp.path().join("nao-existe.db")).is_err());
        let ruim = tmp.path().join("ruim.db");
        fs::write(&ruim, b"lixo").unwrap();
        assert!(validar_backup(&ruim).is_err());
    }

    #[test]
    fn checkpoint_truncate_em_banco_wal_nao_falha() {
        let tmp = TempDir::novo("checkpoint");
        let (conn, _db) = banco_wal(tmp.path(), 10);
        checkpoint_truncate(&conn).unwrap();
        assert_eq!(integrity_check(&conn).unwrap(), vec!["ok".to_string()]);
    }

    #[test]
    fn integrity_check_detecta_corrupcao() {
        let tmp = TempDir::novo("integridade");
        let (conn, db) = banco_wal(tmp.path(), 10);
        checkpoint_truncate(&conn).unwrap();
        drop(conn);
        let mut bytes = fs::read(&db).unwrap();
        let meio = bytes.len() / 2;
        for b in bytes.iter_mut().skip(meio).take(16) {
            *b ^= 0xFF;
        }
        fs::write(&db, &bytes).unwrap();
        assert!(integridade_ok(&db).is_err());
    }
}
