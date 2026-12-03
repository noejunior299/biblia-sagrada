# Proposta/Resolução #56 + #65 — branch `agent/issue-56`

Este arquivo existe como ponto de integração sem conflito (ver `docs/bench-56.md`
para o bench antes/depois). A `desktop-icon` (`agent/issue-52`) tinha edições
concorrentes; o trabalho foi feito numa worktree isolada `/tmp/opencode/agent-issue-56`
sobre a base `cb1c9ca`, em `agent/issue-56`, sem tocar `src/native_menu.rs`.

## Escopo

- **#56 (`src/app.rs` + `src/ui/*`)**: caches por frame invalidados em mutação;
  sem `.clone()`/`.cloned()` por frame; `versiculo_dia` cacheado 1×/dia;
  `estatisticas()`/`COUNT(*)` não por frame; sem consulta SQLite por frame.
  Arquivos: `app.rs`, `ui/{inicio,historico,favoritos,anotacoes,biblia,busca,
  configuracoes,overlays,testes}.rs`.
- **#65 (`src/data/service.rs`)**: `impl Drop` best-effort
  `PRAGMA wal_checkpoint(TRUNCATE)`; `pub fn checkpoint_wal`; app `save`/`on_exit`
  checkpoint; teste medindo `-wal` após `drop`.
- **#65 app**: `app.on_exit`/`app.save` (`src/app.rs`).

## Integração

`git checkout agent/issue-56`. Sem `docs/proposta-56-65.md` conflict; se houver
merge com `agent/issue-52`, resolver `app.rs`/`ui` manualmente (arquivos distintos
de `src/native_menu.rs`).
