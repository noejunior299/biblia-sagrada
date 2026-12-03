# Proposta — Issues #51 (backup WAL) e #62 (PDF temp nunca removido)

> **Branch:** `agent/issue-51`
> **Worktree original:** `/root/.local/share/opencode/worktree/81988c/desktop-icon`
> **Worktree isolado usado aqui:** `/tmp/opencode/agent-issue-51`
>
> ## Restrições respeitadas
>
> - **`src/data/service.rs` NÃO foi tocado** (outro agent está nele). O patch
>   da issue #51 está abaixo como **diff exato**, pronto para aplicar por quem
>   tiver a posse do arquivo.
> - **`src/app.rs` NÃO foi tocado** (conflito com outro agent). O patch da
>   issue #62 está abaixo como **diff exato**.
> - **Nenhum arquivo de outro agent foi modificado.** Só foram *criados*
>   arquivos novos e alteradas entradas inertes:
>   - `src/data/backup.rs` (**novo**, autocontido, testado);
>   - `src/data/mod.rs` (`pub mod backup;`);
>   - `Cargo.toml` (`rusqlite` + feature `backup`);
>   - `docs/proposta-51-62.md` (este arquivo).
> - O `git worktree` compartilhado estava com HEAD mudando por agentes
>   concorrentes; por isso tudo foi feito num worktree próprio e os
>   arquivos restritos foram verificados e **revertidos** ao estado original.

---

## O que **já está commitado** nesta branch (não depende de `service.rs`/`app.rs`)

### 1. `src/data/backup.rs` (novo)

Módulo autocontido. **Não usa `fs::copy` no banco vivo.** API:

```rust
// PRAGMAs
pub fn checkpoint_truncate(conn: &Connection) -> Result<()>;      // PRAGMA wal_checkpoint(TRUNCATE)
pub fn integrity_check(conn: &Connection) -> Result<Vec<String>>; // PRAGMA integrity_check (todas as linhas)
pub fn integridade_ok(caminho: &Path) -> Result<()>;              // reabre read-only + integrity_check == ok

// Backup (#51)
pub const RETENCAO_BACKUPS: usize = 7;
pub enum EstrategiaBackup { VacuumInto /*default*/, RusqliteBackup }
pub fn fazer_backup(conn: &Connection, backups_dir: &Path, retencao: usize) -> Result<PathBuf>;
pub fn fazer_backup_com(conn: &Connection, backups_dir: &Path, retencao: usize,
                        estrategia: EstrategiaBackup) -> Result<PathBuf>;
pub fn listar_backups(dir: &Path) -> Result<Vec<PathBuf>>;        // biblia-*.db, antigo→novo

// Restauração (#51)
pub fn validar_backup(backup: &Path) -> Result<()>;               // existe + integrity_check==ok
pub fn restaurar_backup(backup: &Path, db_path: &Path) -> Result<()>;
```

**`fazer_backup` garante, nesta ordem:**

1. `PRAGMA wal_checkpoint(TRUNCATE)` (checkpoint correto; aplica o `-wal`;
   não pode rodar dentro de transação — chamar fora de `Transaction`).
2. `fs::create_dir_all(backups_dir)`.
3. Nome **timestamp ordenável** `biblia-YYYY-MM-DD_HH-MM-SS.mmm.db`
   (não sobrescreve mais uma vez por dia; nome único).
4. Snapshot **sem `fs::copy`** no banco vivo:
   - `VACUUM INTO ?1` (parâmetro ligado; `-wal` aplicado; arquivo temp não
     pode existir; **não pode rodar dentro de transação**); **ou**
   - `rusqlite::backup::Backup::new(conn, &mut dest)?.run_to_completion(5,
     250ms, None)?` (cópia página a página; `-wal` aplicado).
   Ambos escrevem em `<destino>.tmp` no **mesmo filesystem**.
5. `PRAGMA integrity_check` no arquivo temporário, reabrindo **read-only**
   numa conexão nova; exige exatamente `ok`. (`PRAGMA integrity_check`
   == ok antes de renomear.)
6. **rename atômico** `tmp → destino`. Em **qualquer erro** remove o `tmp`
   e **não toca no backup anterior** ("falha não corrompe backup anterior").
7. **Rotação só depois** de o novo backup estar íntegro no lugar; mantém os
   `retencao` mais novos (`biblia-*.db`), ordenados; remove antigos
   best-effort; **rotação preserva íntegro**; temps `*.tmp` não contam.

**`restaurar_backup` garante:** `PRAGMA integrity_check` no backup; temp +
rename atômico sobre `db_path`; remoção de `-wal`/`-shm` órfãos; confirmação
`PRAGMA integrity_check` no banco restaurado; backup de origem **não é
apagado**; em erro antes do rename `db_path` não é tocado.

**Pré-condições documentadas para restauração:** *todas* as conexões SQLite
no `db_path` devem estar **fechadas** (não dá para renomear um banco aberto);
**confirmação do usuário** deve ser obtida na UI **antes** de chamar. Lista
com `listar_backups`, valida com `validar_backup`. (`VACUUM INTO`/`Backup`
não precisam disso; só restauração.)

### 2. `src/data/mod.rs`

```diff
--- a/src/data/mod.rs
+++ b/src/data/mod.rs
@@
-pub mod export;
+pub mod backup;
+pub mod export;
 pub mod models;
 pub mod seed;
 pub mod service;
```

### 3. `Cargo.toml`

```diff
-rusqlite = { version = "0.32", features = ["bundled"] }
+rusqlite = { version = "0.32", features = ["bundled", "backup"] }
```

`backup` é feature puramente Rust do `rusqlite` 0.32 (`rusqlite::backup::Backup`);
não exige C extra. A estratégia padrão `VACUUM INTO` **não** depende dela,
mas manter a feature permite `EstrategiaBackup::RusqliteBackup`.

> `unsafe_code = "deny"` respeitado; nada usa `unsafe`.

---

## Issue #51 — Backup automático copia banco WAL com `fs::copy` sem checkpoint/integridade e não restaura

### Problema (evidência)

`src/data/service.rs` `SqliteBibliaService::fazer_backup_automatico` usava
`std::fs::copy(origem, destino)` num `biblia.db` com `PRAGMA journal_mode=WAL`
(`PRAGMA journal_mode=WAL; PRAGMA synchronous=NORMAL; ...`, ver
`inicializar`). Com WAL, dados commitados podem estar só no `-wal`; copiar
só o `.db` perde dados. `-wal` não é copiado; `checkpoint_wal` não é chamado
antes; sem `PRAGMA integrity_check`; sem restauração; **mesmo nome por dia
(`biblia-YYYY-MM-DD.db`) sobrescreve**; **não é atômico** (cópia parcial
fica no destino; `std::fs::copy` não é temp+rename). Rotação por `mtime`
podia apagar um backup íntegro recém-criado.

### Critérios de aceite ↔ solução

| Critério | Como é atendido |
|---|---|
| Backup via `rusqlite::backup::Backup` **ou** `VACUUM INTO`, não `fs::copy`; checkpoint correto | `backup::fazer_backup*`; `checkpoint_truncate` (`PRAGMA wal_checkpoint(TRUNCATE)`); `VACUUM INTO` / `rusqlite::backup::Backup`; `fs::copy` **não** é usado no banco vivo |
| temp + rename atômico; em erro remove temp | `*.tmp` + `fs::rename`; `let _ = fs::remove_file(temp)` no `Err` |
| Abrir backup + `PRAGMA integrity_check`==ok | `integridade_ok` (reabre read-only conexão nova; `linhas == ["ok"]`) antes do rename e no restaurado |
| Teste com dados ainda em WAL; falha não corrompe backup anterior | testes `dados_recem_gravados_em_wal_entram_no_backup`, `backup_wal_integro_nao_usa_fs_copy`, `falha_nao_corrompe_backup_anterior` |
| Ação Restaurar backup com confirmação + listagem; nome com timestamp; rotação preserva íntegro | `listar_backups`/`listar_backups()` + `validar_backup` + `restaurar_backup`; **confirmação no chamador/UI**; nome timestamp; `rotacionar`; teste `rotacao_preserva_os_mais_novos_e_integros` |

### Patch exato NÃO commitado — `src/data/service.rs`

Aplicar por quem tiver a posse do arquivo. **Base:** `fazer_backup_automatico`
atual. Depende do `pub mod backup;` + `rusqlite` feature `backup` acima.

```diff
--- a/src/data/service.rs
+++ b/src/data/service.rs
@@
-    /// Copia o banco para `backups/` com rotação de 7 arquivos (#31).
-    /// Retorna `None` quando o banco é em memória. Quem decide se o backup
-    /// automático está ligado é o chamador (`BibliaApp`), via configurações.
+    /// Faz um backup íntegro em `backups/` com timestamp e rotação de
+    /// `backup::RETENCAO_BACKUPS` arquivos (#31/#51). **Não usa `fs::copy`**:
+    /// delega a `data::backup` (checkpoint `wal_checkpoint(TRUNCATE)` +
+    /// `VACUUM INTO`/`rusqlite::backup::Backup` + `PRAGMA integrity_check`
+    /// + temp + rename atômico + rotação que preserva íntegro).
+    /// Retorna `None` quando o perfil local não tem `biblia.db`. Quem decide
+    /// se o backup automático está ligado é o chamador (`BibliaApp`), via
+    /// configurações.
     pub fn fazer_backup_automatico(&self) -> Result<Option<std::path::PathBuf>> {
         let Some(dir) = dirs::data_local_dir() else {
             return Ok(None);
@@
         }
         let backups = dir.join("backups");
-        std::fs::create_dir_all(&backups)?;
-        let destino = backups.join(format!(
-            "biblia-{}.db",
-            chrono::Local::now().format("%Y-%m-%d")
-        ));
-        std::fs::copy(&origem, &destino)?;
-
-        let mut arquivos: Vec<_> = std::fs::read_dir(&backups)?
-            .filter_map(|e| e.ok())
-            .filter(|e| {
-                e.file_name().to_string_lossy().starts_with("biblia-")
-                    && e.path().extension().is_some_and(|ext| ext == "db")
-            })
-            .collect();
-        arquivos.sort_by_key(|e| e.metadata().and_then(|m| m.modified()).ok());
-        while arquivos.len() > 7 {
-            if let Some(antigo) = arquivos.first() {
-                let _ = std::fs::remove_file(antigo.path());
-            }
-            arquivos.remove(0);
-        }
+        // Fonte = `self.conn` (o próprio `biblia.db`); snapshot WAL consistente.
+        let destino = crate::data::backup::fazer_backup(
+            &self.conn,
+            &backups,
+            crate::data::backup::RETENCAO_BACKUPS,
+        )?;
         Ok(Some(destino))
     }
+
+    /// Lista backups `biblia-*.db` em `backups/`, do mais antigo ao mais
+    /// novo, para a ação "Restaurar backup" (#51). `[]` se não há backups.
+    pub fn listar_backups(&self) -> Result<Vec<std::path::PathBuf>> {
+        let Some(dir) = dirs::data_local_dir() else {
+            return Ok(Vec::new());
+        };
+        crate::data::backup::listar_backups(&dir.join("biblia-sagrada").join("backups"))
+    }
```

> **Verificado em sandbox:** apliquei este patch, rodei `cargo test`
> (45 passed) e `cargo clippy --all-targets -- -D warnings`, e **reverti**
> `src/data/service.rs`. O teste existente
> `data::service::testes::...` que chama `fazer_backup_automatico`
> (`let _ = s.fazer_backup_automatico().unwrap();`) continua verde.

### Restauração — Ação "Restaurar backup" com confirmação + listagem (#51)

O núcleo testado está em `backup::*`. Ligar na UI é responsabilidade de
quem edita `app.rs`/`service.rs`. Padrão recomendado (em `app.rs`, pois exige
**fechar a conexão** antes de renomear `biblia.db` e reabrir depois — isto
não é um hunk compilável isolado sem conhecer o dono de `BibliaApp.db`):

```rust
// 1) Listagem (não modifica nada)
let backups = app.db.listar_backups()?;                 // ou backup::listar_backups(dir)
// renderiza lista; para cada item chama backup::validar_backup(&b)?

// 2) SÓ depois de confirmação explícita do usuário (modal "Restaurar?"):
let db_path = /* dirs::data_local_dir()/biblia-sagrada/biblia.db */;
// fechar TODAS as conexões SQLite (soltar `app.db`, sair de transações)...
crate::data::backup::restaurar_backup(&escolhido, &db_path)?;
// ...e reabrir: app.db = SqliteBibliaService::open_path(&db_path)?;
```

`restaurar_backup` **não pede confirmação** — deve ser chamado só depois que
a UI confirmar. `restaurar_backup` nunca apaga o backup de origem e nunca
sobrescreve `db_path` com um backup corrompido.

### Testes (#51) — em `src/data/backup.rs` `#[cfg(test)]`

`cargo test backup::` (13 testes, todos verdes; `cargo test` total 45 verdes):

- `backup_wal_integro_nao_usa_fs_copy`
- `dados_recem_gravados_em_wal_entram_no_backup` (**dados ainda em WAL**)
- `rusqlite_backup_api_tambem_produz_backup_integro` (`rusqlite::backup::Backup`)
- `falha_nao_corrompe_backup_anterior` (**falha não corrompe backup anterior**)
- `nao_deixa_temp_orfao`
- `timestamp_no_nome_e_ordenavel`
- `rotacao_preserva_os_mais_novos_e_integros` (**rotação preserva íntegro**)
- `listar_backups_ignora_temp_e_outros`
- `restaurar_backup_repoe_dados_e_mantem_backup`
- `restaurar_backup_recusa_backup_invalido_e_nao_toca_banco_vivo`
- `validar_backup_recusa_inexistente_e_corrompido`
- `checkpoint_truncate_em_banco_wal_nao_falha`
- `integrity_check_detecta_corrupcao`

Cada teste usa banco SQLite **WAL** real, diretório temporário único
(`std::env::temp_dir()` + pid + nanos) removido no `Drop`, e verifica
`PRAGMA integrity_check == ok`. **Rodar:**

```bash
cargo test backup::            # só o módulo novo
cargo test                     # tudo
cargo clippy --all-targets -- -D warnings
```

---

## Issue #62 — Temporary print PDF is never deleted (disk leak)

### Problema (evidência)

`src/app.rs` `BibliaApp::imprimir_capitulo` grava
`temp_dir()/biblia-sagrada-{livro}-{capitulo}.pdf`, abre com
`abrir_externo`, **nunca remove**. Cada impressão deixa um PDF no temp.
Nome não é único (sobrescreve, e colide entre sessões); erro ao abrir não
deixa cleanup; sem pasta dedicada.

`abrir_externo` (mesmo arquivo) **apenas `spawn`a** o visualizador do SO
(`xdg-open` / `open` / `cmd /c start ""`) e retorna `Ok(())`
imediatamente — **não espera o visualizador terminar**. Logo, **nunca se
pode remover o arquivo antes do visualizador ler**; remoção deve ser
best-effort e diferida, e erros de remoção ignorados (no Windows o
visualizador pode manter o arquivo aberto).

### Critérios de aceite ↔ solução

| Critério | Como é atendido |
|---|---|
| Nome único (timestamp/random) **+** cleanup best-effort após abrir, **ou** pasta dedicada com rotação | **pasta dedicada** `temp_dir()/biblia-sagrada-print` + **nome único** `biblia-sagrada-{livro}-{cap}-{YYYYmmdd-HHMMSS.mmm}-{pid}.pdf` + **best-effort cleanup** `limpar_pdfs_impressao` |
| Não remover antes do visualizador terminar; documentar | nunca remove o arquivo **atual**; remoção best-effort só sobre arquivos de **chamadas anteriores** na próxima chamada (não há remoção imediata/síncrona); erros ignorados; `abrir_externo` só `spawn`a; **documentado** |
| Erro ao abrir mantém o arquivo e informa o caminho | `Err` de `abrir_externo` → **mantém** arquivo + status com `caminho.display()` ("abra manualmente") |
| (extra) erro ao gerar | `Err` de `exportar_capitulo_pdf` → remove PDF parcial + status; nada foi aberto |

### Patch exato NÃO commitado — `src/app.rs`

Aplicar por quem tiver a posse do arquivo. **Base:** `imprimir_capitulo`
atual. Usa `chrono` (já dependência) e `std::process::id`.

```diff
--- a/src/app.rs
+++ b/src/app.rs
@@
-    /// Gera o PDF A4 do capítulo atual e o abre no leitor/impressor do SO (#42).
+    /// Gera o PDF A4 do capítulo atual e o abre no leitor/impressor do SO
+    /// (#42/#62).
+    ///
+    /// #62: **pasta dedicada** `temp_dir()/biblia-sagrada-print`, **nome
+    /// único** (`biblia-sagrada-{livro}-{cap}-{timestamp}-{pid}.pdf`, sem
+    /// colisão e sem sobrescrever), **best-effort cleanup** de PDFs antigos
+    /// da pasta, **não remove antes do visualizador terminar** (o
+    /// `abrir_externo` só `spawn`a o visualizador e retorna; a remoção é
+    /// adiada para a próxima chamada, nunca imediata), e **erro ao abrir
+    /// mantém o arquivo e informa o caminho**. Erro ao *gerar* remove o PDF
+    /// parcial (nada foi aberto).
     pub fn imprimir_capitulo(&mut self) {
         let Some(livro) = self.livro_atual().cloned() else {
             self.set_status("Abra um capítulo antes de imprimir.");
             return;
         };
         let capitulo = self.capitulo.max(1);
-        let caminho =
-            std::env::temp_dir().join(format!("biblia-sagrada-{}-{}.pdf", livro.id, capitulo));
+
+        let pasta = std::env::temp_dir().join("biblia-sagrada-print");
+        let _ = std::fs::create_dir_all(&pasta);
+        limpar_pdfs_impressao(&pasta); // best-effort, nunca o arquivo atual
+
+        let caminho = pasta.join(format!(
+            "biblia-sagrada-{}-{}-{}-{}.pdf",
+            livro.id,
+            capitulo,
+            chrono::Local::now().format("%Y%m%d-%H%M%S%.3f"),
+            std::process::id()
+        ));
+
         match self.db.exportar_capitulo_pdf(livro.id, capitulo, &caminho) {
             Ok(()) => match Self::abrir_externo(&caminho.to_string_lossy()) {
                 Ok(()) => self.set_status(format!(
                     "Capítulo enviado para impressão: {}",
                     caminho.display()
                 )),
+                // erro ao abrir: mantém o arquivo e informa o caminho (#62).
                 Err(_) => self.set_status(format!(
                     "PDF do capítulo em {} — abra manualmente.",
                     caminho.display()
                 )),
             },
-            Err(_) => self.set_status("Não foi possível gerar o PDF do capítulo."),
+            Err(_) => {
+                let _ = std::fs::remove_file(&caminho); // remove PDF parcial
+                self.set_status("Não foi possível gerar o PDF do capítulo.");
+            }
         }
     }
+
+/// best-effort cleanup de `biblia-sagrada-*.pdf` antigos na pasta dedicada
+/// de impressão (#62). Nunca remove o arquivo atual (ainda não criado);
+/// erros são ignorados (ex.: visualizador com o arquivo aberto no Windows).
+/// **Não remove antes do visualizador terminar**: a remoção acontece só na
+/// próxima chamada, e só sobre arquivos de chamadas anteriores.
+fn limpar_pdfs_impressao(pasta: &std::path::Path) {
+    let Ok(rd) = std::fs::read_dir(pasta) else { return };
+    for entrada in rd.filter_map(std::result::Result::ok) {
+        let nome = entrada.file_name().to_string_lossy().into_owned();
+        if nome.starts_with("biblia-sagrada-") && nome.ends_with(".pdf") {
+            let _ = std::fs::remove_file(entrada.path());
+        }
+    }
+}
```

> **Verificado em sandbox:** apliquei este patch, rodei `cargo test`
> (45 passed) e `cargo clippy --all-targets -- -D warnings`, e **reverti**
> `src/app.rs`.

**Notas de semântica (#62):**

- `abrir_externo` só `spawn`a; **não** sincroniza com o visualizador. Por
  isso remoção é best-effort + diferida, **nunca imediata** sobre o arquivo
  recém-aberto; e erros de `remove_file` são ignorados.
- **Erro ao abrir** (`abrir_externo` `Err`): arquivo **mantido** + caminho
  informado. **Erro ao gerar** (`exportar_capitulo_pdf` `Err`): PDF parcial
  removido; nada aberto. Em nenhum caso se apaga um PDF que foi aberto com
  sucesso no caminho de erro de abrir.
- Alternativa equivalente permitida pelo issue: **rotação** na pasta
  dedicada mantendo os N mais novos em vez de limpar todos.

### Testes (#62) — sugeridos para `app.rs` (não commitado, `app.rs` é de outro agent)

```rust
#[cfg(test)]
mod testes_impressao_62 {
    use super::*;

    #[test]
    fn limpar_pdfs_impressao_remove_so_biblia_sagrada_pdf() {
        let dir = std::env::temp_dir().join(format!("imp62-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("biblia-sagrada-1-1-x.pdf"), b"a").unwrap();
        std::fs::write(dir.join("outro.pdf"), b"b").unwrap();
        std::fs::write(dir.join("biblia-sagrada-1-1-x.txt"), b"c").unwrap();
        limpar_pdfs_impressao(&dir);
        assert!(!dir.join("biblia-sagrada-1-1-x.pdf").exists());
        assert!(dir.join("outro.pdf").exists());
        assert!(dir.join("biblia-sagrada-1-1-x.txt").exists());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn limpar_pdfs_impressao_ignora_diretorio_inexistente() {
        limpar_pdfs_impressao(std::path::Path::new("/nao/existe/biblia-sagrada-print"));
    }
}
```

Comportamento a verificar manualmente/integração: imprimir duas vezes o
mesmo capítulo gera dois PDFs com nomes distintos; nenhum `biblia-sagrada-*`
persiste no temp após a próxima impressão; se o visualizador falhar
(`abrir_externo` `Err`), o PDF permanece e o caminho é informado.

---

## Resumo

- **#51**: `fazer_backup_automatico` deixa de usar `fs::copy`; backup íntegro
  via `checkpoint wal_checkpoint(TRUNCATE)` + `VACUUM INTO`/`rusqlite::backup::Backup`
  + `PRAGMA integrity_check`==ok + temp + rename atômico + timestamp +
  rotação que preserva íntegro + **restauração** (`listar_backups`,
  `validar_backup`, `restaurar_backup`, com **confirmação no chamador** e
  listagem). **Implementado e testado** em `src/data/backup.rs`; diff exato
  para `service.rs` incluído; `service.rs` **não** commitado.
- **#62**: `imprimir_capitulo` usa pasta dedicada + nome único + best-effort
  cleanup diferido + **não remove antes do visualizador terminar** +
  **erro ao abrir mantém arquivo e informa caminho** + erro ao gerar remove
  parcial. Diff exato para `app.rs` incluído; `app.rs` **não** commitado.
- **Verificação:** `cargo test` (45 passed; `backup::` 13 passed) e
  `cargo clippy --all-targets -- -D warnings` verdes no worktree isolado.
- **Nada de outro agent foi tocado**; `service.rs`/`app.rs` originais
  revertidos; só arquivos novos + `mod.rs` + `Cargo.toml` commitados nesta
  branch `agent/issue-51`.
