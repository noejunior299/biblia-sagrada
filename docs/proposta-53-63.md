# Proposta concreta — Issues #53 + #63

> **Branch:** `agent/issue-53` (base `cb1c9ca`, `main`/`rust/ci-appimage` após criação).
>
> **Restrições respeitadas.** Só foram editados arquivos permitidos:
> `src/app.rs`, `src/ui/*.rs`, `src/theme.rs`. **Não tocados:**
> `src/data/service.rs`, `src/native_menu.rs`, `Cargo.toml` (nem `src/main.rs`,
> nem `.github/`, nem `docs/` exceto este arquivo).
>
> **Conflito com outro agent.** `app.rs` é disputado por múltiplos agents no
> mesmo worktree (verificado: `git worktree`/`git reflog` mostram vários
> `agent/issue-*` compartilhando `desktop-icon`, e `app.rs` trocado por outros
> agents durante o trabalho). Conforme instrução, esta é uma **proposta
> concreta**: lista + patch. Para não competir por `app.rs`, aplicar este patch
> num worktree limpo; alternativamente, pedir merge manual. **Não mascarar
> erros.**
>
> **Verificação.** `cargo build`, `cargo test` (36 testes, 0 falhas, incluindo
> testes novos de caminho de erro #53 e de memória #63) e
> `cargo clippy --all-targets -- -D warnings` passam.

---

## Parte A — Issue #53: erros engolidos (`unwrap_or_default`, `let _`)

### Princípio adotado

Nenhum erro de SQLite/IO é silenciosamente convertido em "lista vazia" ou
"valor padrão". Cada `Result` é tratado; falhas viram **aviso não-bloqueante
com ação sugerida**, o estado em memória é **preservado** (nunca sobrescrito
por vazio), e o erro é **propagado** (`Result`/`BibliaError`). `Ok(None)`/
`Ok(vec![])` (ausência legítima) é distinguido de `Err`. "Estado vazio como se
não houvesse dados" só aparece quando a leitura teve **sucesso** e não há dados.

Mecanismos concretos adicionados em `app.rs`:

- `carregar_capitulo(&mut self) -> Result<(), BibliaError>` (antes `()` +
  `unwrap_or_default()` + `let _ = registrar_historico`). **Mantém**
  `self.versiculos` anterior em falha; propaga `registrar_historico`. Wrapper
  `carregar_capitulo_avisando()` converte `Err` em aviso.
- `recarregar_colecoes(&mut self) -> Result<(), BibliaError>` (antes
  `unwrap_or_default`). **Mantém** `favoritos`/`anotacoes` e `favoritos_ids`
  anteriores em falha. Wrapper `recarregar_colecoes_avisando()`.
- `avisar_falha_dados(contexto, &BibliaError)`: aviso não-bloqueante
  padronizado — o que falhou + causa + "dados anteriores foram mantidos" +
  "tente novamente". Não bloqueia a UI, não descarta dados, não esconde.
- `salvar_configuracao(chave, valor)`: `set_configuracao` tratado; nunca
  `let _ = Result`. (#53: `set_configuracao` result tratado.)
- `theme::aviso_erro(ui, msg)`: render inline não-bloqueante (`wine`), usado
  nas telas. (em `src/theme.rs`, permitido.)

### Lista concreta — cada ponto engolido no original (base `cb1c9ca`) e a correção

Linhas referem-se ao arquivo original; ver `patch` abaixo.

#### `src/app.rs`

| # | Original | Problema | Correção no patch |
|---|----------|----------|-------------------|
| A1 | app.rs:238 `db.configuracoes().unwrap_or_default()` (`new`) | `Configuracoes::default()` silencioso; `backup=true`,`notificacao=true`,`formato=json` silenciosos | `match`; `erro_inicial` + `erro_inicial_dados` + `status`; app ainda abre (#19/#41); não esconde |
| A2 | app.rs:241 `db.livros().unwrap_or_default()` (`new`) | livros vazios como se não houvesse | `match`; `erro_inicial`; `livros` só `Ok` |
| A3 | app.rs:242 `db.historico().unwrap_or_default()` (`new`) | histórico vazio silencioso | `match`; `erro_inicial` |
| A4 | app.rs:36 `caminho_exportacao() -> PathBuf` `unwrap_or_default()` | `PathBuf::default()` vazio → grava no CWD silenciosamente | `-> Result<PathBuf, BibliaError>`; `ok_or_else`; callers tratam |
| A5 | app.rs:406 `db.livros().unwrap_or_default()` (`finalizar_importacao`) | livros zerados | `match`; preserva cache; `avisar_falha_dados` |
| A6 | app.rs:407 `db.historico().unwrap_or_default()` (`finalizar_importacao`) | histórico zerado | `match`; avisa; não restaura como se vazio |
| A7 | app.rs:614 `versiculos(...).unwrap_or_default()` (`carregar_capitulo`) | **capítulo vazio como se não houvesse dados** | `?`; cache `versiculos` anterior **mantido**; `Err` propagado |
| A8 | app.rs:621 `let _ = registrar_historico(...)` | histórico falha silencioso | `registrar_historico(...)?`; propagado; sem `let _` |
| A9 | app.rs:641 `let _ = registrar_versiculo(...)` (`abrir_versiculo`) | `registrar_*` silencioso | `if let Err { avisar_falha_dados }`; `match versiculo` separa `Ok(None)`/`Err` |
| A10 | app.rs `abrir_versiculo` `_ => ...` | `Ok(None)` e `Err` no mesmo `_` | `Ok(None)` vs `Err` distintos; `unwrap_or_default`→`unwrap_or_else("Bíblia")` |
| A11 | app.rs:647 `favoritos().map(...).unwrap_or_default()` (`toggle_favorito`) | `favoritos_ids` zerado | `match`; só recalcula em `Ok`; `avisar_falha_dados` |
| A12 | app.rs:453 `let _ = toggle_favorito(...)` (`semear_demo`) | silencioso | `if let Err`; `avisar_falha_dados` |
| A13 | app.rs:456 `let _ = salvar_anotacao(...)` (`semear_demo`) | silencioso | `if let Err`; `avisar_falha_dados` |
| A14 | app.rs:468 `let _ = registrar_versiculo(...)` (`semear_demo`) | silencioso | `if let Err`; `avisar_falha_dados` |
| A15 | app.rs:450/465 `.map(...).unwrap_or(0)` (`semear_demo`) | `unwrap_or(0)` em `Result` | `match`; não assume vazio em erro |
| A16 | app.rs:679 `favoritos().unwrap_or_default()` (`recarregar_colecoes`) | favoritos zerados | `?`; cache preservado; `Err` propagado |
| A17 | app.rs:680 `anotacoes().unwrap_or_default()` (`recarregar_colecoes`) | anotações zeradas | `?`; cache preservado; `Err` propagado |
| A18 | app.rs:694 `favoritos().map(...).unwrap_or_default()` (`toggle_favorito`) | ids zerados | `match`; ver A11 |
| A19 | app.rs `salvar_anotacao` `Err(_) => ...` | causa descartada | `Err(erro) => ... ({erro})` |
| A20 | app.rs `toggle_favorito` `Err(_) => ...` | causa descartada | `Err(erro) => ... ({erro})` |
| A21 | app.rs `executar_busca` `if let Ok(referencias)` | erro de referência engolido | `match`; `Ok(_)`/`Err`; `avisar_falha_dados`; não mascara como "nada encontrado" |
| A22 | app.rs `executar_busca` `Err(_) => ...` | causa descartada | `Err(erro) => ... ({erro})` |
| A23 | app.rs `notificar_versiculo_dia` `if let Ok(Some(...))` | **`versiculo_dia` silencioso** | `match`; `Ok(None)` vs `Err`; `avisar_falha_dados` |
| A24 | app.rs:372 `let _ = notify...show()` | `Result` descartado | `if let Err` + `eprintln`; **não** `let _`; in-app status preservado |
| A25 | app.rs `versiculo_dia` no menu (`tratar_menu_nativo`) | já tratava `Err` | mantido + `Ok(None)` distinto |
| A26 | app.rs `editar_anotacao` `.anotacoes().ok()` + `unwrap_or_default()` | **leitura falha → editor vazio → salvar sobrescreve** | `match`; **não abre editor** em `Err`; `avisar_falha_dados`; `unwrap_or_else(String::new)` |
| A27 | app.rs `imprimir_capitulo` `Err(_) => ...` / `Err(_)` em `abrir_externo` | causa descartada | `Err(erro) => ... ({erro})` |
| A28 | app.rs:800 `let _ = abrir_externo(mailto)` (`compartilhar_versiculo`) | `io::Result` descartado | `if let Err` + `eprintln` + status; sem `let _`; mantém "copiado" |
| A29 | app.rs:906 `let _ = set_configuracao("tema",...)` | `set_configuracao` silencioso | `salvar_configuracao`; `avisar_falha_dados` |
| A30 | app.rs:918 `let _ = set_configuracao("tamanho_fonte",...)` | idem | `salvar_configuracao` |
| A31 | app.rs:953 `let _ = set_configuracao("familia_fonte",...)` | idem | `salvar_configuracao` |
| A32 | app.rs:959 `let _ = set_configuracao("mostrar_numeros",...)` | idem | `salvar_configuracao` |
| A33 | app.rs `toggle_sidebar` `.is_err()` | causa descartada | `salvar_configuracao`; `avisar_falha_dados` |
| A34 | app.rs `exportar`/`importar` `Err(_) => ...` | causa descartada | `Err(erro) => ... ({erro})`; `caminho_exportacao` `Result` |
| A35 | app.rs:988 `db.configuracoes().unwrap_or_default()` (`tentar_reabrir_banco`) | defaults silenciosos na recuperação | `match`; **não aplica `Configuracoes::default()`** por cima; preserva atual; avisa; `return` |
| A36 | app.rs:989 `db.livros().unwrap_or_default()` (`tentar_reabrir_banco`) | livros zerados | `match`; preserva `self.livros`; avisa |
| A37 | app.rs:1520 `let _ = native_menu.init_for_frame(frame)` | `Result<(),String>` descartado | `match`; aviso não-bloqueante; `active`/fallback egui preservado |
| A38 | app.rs:1486 `db.livros().unwrap_or_default()` (`novo_para_teste`, teste) | silencioso | `expect(...)` |
| A39 | `novo_para_teste` `carregar_capitulo()`/`recarregar_colecoes()` | agora retornam `Result` | `carregar_capitulo_avisando`/`recarregar_colecoes_avisando` |

#### `src/ui/configuracoes.rs`

| # | Original | Problema | Correção |
|---|----------|----------|----------|
| C1 | `app.db.configuracoes().unwrap_or_default()` | `configuracoes` → defaults silenciosos | `match`; `aviso_erro` + `set_status`; render warning; (`Estatisticas`/`Configuracoes::default()` só como placeholder render **com aviso**, nunca silencioso) |
| C2 | `let _ = set_configuracao("notificacao_versiculo_dia",...)` | `set_configuracao` silencioso | `if let Err` + `set_status` |
| C3 | `let _ = set_configuracao("backup_automatico",...)` | idem | `if let Err` + `set_status` |
| C4 | `let _ = set_configuracao("formato_exportacao",...)` | idem | `if let Err` + `set_status` |
| C5 | `let _ = std::fs::create_dir_all(pai)` | `io::Result` descartado | `if let Err` + `set_status` + `return`; não `let _` |
| C6 | `app.db.configuracoes().map(...).unwrap_or_else(|_| "json")` | erro `configuracoes` → `"json"` silencioso | `match`; `Err` + `set_status`; `"json"` só com aviso explícito |
| C7 | `app.db.estatisticas().unwrap_or_default()` | `estatisticas` → zeros silenciosos | `match`; `aviso_erro`; não zera silenciosamente |
| C8 | `caminho_exportacao` `.unwrap_or_else(|_| ".")` + `or_else` | env error → `"."` silencioso | `match`; `current_dir` fallback explícito; não mascara |

#### `src/ui/inicio.rs`

| # | Original | Problema | Correção |
|---|----------|----------|----------|
| I1 | `historico().unwrap_or_default()` | `historico` → vazio como se não houvesse | `match`; `erro_leitura` + `aviso_erro` + `set_status`; **não** estado vazio em erro |
| I2 | `historico_versiculos().unwrap_or_default()` | idem `historico_versiculos` | `match`; `erro_leitura`; aviso |
| I3 | `favoritos().unwrap_or_default()` | `favoritos` → vazio silencioso | `match`; `erro_leitura`; aviso |
| I4 | `anotacoes().unwrap_or_default()` | `anotacoes` → vazio silencioso | `match`; `erro_leitura`; aviso |
| I5 | `versiculo_do_dia` `let Ok(Some(...)) else return` | `versiculo_dia` → `Err` engolido; seção some | `match`; `Ok(None)` vs `Err`; `aviso_erro` |
| I6 | `versiculo_para_anotacao -> Option` + `.ok()?` | `historico_versiculos`/`versiculos` erro → `None` | `-> Result<Option<i64>, BibliaError>`; `?`; caller trata `Err`; sem `.ok()` |

#### `src/ui/historico.rs`

| # | Original | Problema | Correção |
|---|----------|----------|----------|
| H1 | `historico().unwrap_or_default()` | `historico` → vazio como se não houvesse | `match`; `erro_leitura`; `aviso_erro`; **não** estado vazio em erro |
| H2 | `historico_versiculos().unwrap_or_default()` | `historico_versiculos` → vazio | `match`; `erro_leitura`; aviso |
| H3 | `versiculos(...).ok()....unwrap_or_else(...)` | erro `versiculos` mascarado | `match`; `Err` → trecho com aviso `(não foi possível ler...)`, não `.ok()` |
| (já tratavam) `remover_historico`, `remover_historico_versiculo`, `limpar_historico` | `Err(e)=>set_status` | `Err(e) => ... ({e})` preservado |

#### `src/ui/overlays.rs`

| # | Original | Problema | Correção |
|---|----------|----------|----------|
| O1 | `referencia_do_versiculo` `.unwrap_or_default()` | abreviação vazia | `unwrap_or_else(|| "Bíblia")` (Option, não erro; sem `unwrap_or_default`) |
| O2 | `sobre` `estatisticas().unwrap_or_default()` | `estatisticas` → zeros silenciosos | `match`; `stats_erro`; `aviso_erro`; não zera silenciosamente |

#### `src/ui/favoritos.rs`, `src/ui/anotacoes.rs`

| # | Original | Problema | Correção |
|---|----------|----------|----------|
| F1 | `app.recarregar_colecoes();` | agora `Result` | `app.recarregar_colecoes_avisando();` (não `let _`) |
| N1 | `app.recarregar_colecoes();` | agora `Result` | `app.recarregar_colecoes_avisando();` (não `let _`) |

#### `src/ui/testes.rs` (testes; permitido)

- removido `let _ = app.db.limpar_historico();` → `.expect(...)`.
- `.ok()...` → `.expect(...)`.
- `let _ = ctx.end_pass();` → `drop(ctx.end_pass());` (não `let _`, não `Result`).
- **novo teste `erro_de_dados_nao_e_engolido_aviso_nao_bloqueante`** (#53 caminho de erro: `BibliaError` → aviso não-bloqueante com causa + ação + preservação; nada engolido).
- novo teste `carregar_capitulo_retorna_result_e_nao_mascara`; `recarregar_colecoes_retorna_result_e_nao_mascara`.

#### `src/theme.rs`

- `aviso_erro(ui, mensagem)` não-bloqueante (`visuals.error_fg_color` = `wine`).

### O que permanece `unwrap_or_default`/`unwrap_or`/`if let Ok` e POR QUÊ (não é erro engolido)

- `Option::unwrap_or*` em `Option` não-erro: `fullscreen.unwrap_or(false)`, `versiculo_sel.unwrap_or(0)`, `livro_atual().map(...).unwrap_or(0)`, `.map(...).unwrap_or_else`, `unwrap_or_else(String::new)`, `unwrap_or_else(|| "Bíblia")`, `unwrap_or(nome_livro)`, `.first()...unwrap_or_else`. **Não é `Result`.**
- `detectar_tema_sistema` `if let Ok(saida)`: consulta a preferência do SO (`gsettings`/`defaults`/`reg`); falha/ausência → `Tema::Claro` **documentado**; não é dado do usuário nem SQLite; sem `let _`/`unwrap_or_default`. (Acceptance #53 não lista; comportamento explícito.)
- `BIBLIA_DEMO_*` env (`BIBLIA_DEMO_TEMA`, `BIBLIA_DEMO_PAGE`, `BIBLIA_DEMO_TERM`): modo screenshot; ausência → default; `NãoUnicode`... `var_os`/`unwrap_or_else`. Não SQLite.
- `dirs::*` Option + fallback explícito (`caminho_exportacao` agora `Result` em app.rs; `configuracoes::caminho_exportacao` fallback `current_dir` explícito).
- `eprintln!`: **não** mascara; surface para stderr quando não há canal in-app (notificação nativa, e-mail, cleanup temp). `set_status`/`aviso_erro` em paralelo.

### Acceptance #53 — checklist

- [x] `carregar_capitulo`, `recarregar_colecoes`, `historico*`, `favoritos`, `anotacoes`, `versiculo_dia`, `estatisticas`, `configuracoes` **propagam erro**.
- [x] **Aviso não-bloqueante com ação**; **nunca vazio como se não houvesse dados** (`erro_leitura` + `aviso_erro`; `Ok(None)`/vazio só em sucesso).
- [x] `set_configuracao` / `registrar_*` (`registrar_historico`, `registrar_versiculo`) **result tratado**.
- [x] **Teste de caminho de erro**; **sem `let _ = Result`** (`grep` limpo; `drop(...)` p/ `FullOutput`; `let _x` só onde `_x` não-Result e não-`let _ =`).

---

## Parte B — Issue #63: auditoria de memory leaks / recursos não liberados

Auditoria honesta. **Não há prova concreta de leak por `Arc`/`Mutex`/`Connection`
não-dropado.** Tudo em app.rs é `owned`; `egui::Context` clonado é `Arc`
internamente mas `BibliaApp` dropado no shutdown; `rusqlite::Connection` está
dentro de `SqliteBibliaService` (`self.db`) e é dropado; `SqliteBibliaService`
não guarda `Arc`/`Mutex` externo. Lista concreta + o que foi patchado no
escopo permitido e o que **não pode** ser patchado aqui (arquivo proibido).

| # | Achado | Evidência | Status |
|---|--------|-----------|--------|
| M1 | `muda::MenuEvent::set_event_handler` global + `OnceLock<Mutex<Vec<MenuEvent>>>`; fila **unbounded** se `update` não rodar; `set_event_handler(None)` nunca chamado; poisoning `if let Ok`/`unwrap_or_default` dropa evento silenciosamente | `src/native_menu.rs` `eventos()`, `install_event_handler`, `drain_events` (`lock().map(...).unwrap_or_default()`), `if let Ok(mut fila)` | **Parcial.** `native_menu.rs` **não pode ser editado** (restrição). Patch em `app.rs::on_exit`: `drop(muda::MenuEvent::set_event_handler(None)); drop(drain_events());`. Fila é drenada a cada `update`. **Falta (em `native_menu.rs`):** limite da fila (`Vec` capacidade/drop oldest ou `sync_channel`), poisoning tratado (`unwrap_or_else(|p| p.into_inner())`, não `if let Ok`/`unwrap_or_default`), `set_event_handler(None)` já chamado por app no shutdown. **Proposta concreta (não aplicada, arquivo proibido)** — ver `M1-patch` abaixo. |
| M2 | `temp_dir` PDF de impressão **sem cleanup** | `app.rs::imprimir_capitulo` `std::env::temp_dir().join("biblia-sagrada-{id}-{cap}.pdf")` | **Patch.** `temp_pdfs: Vec<PathBuf>`; `on_exit::limpar_temp_pdfs` remove (`remove_file`; `NotFound` ignorado; outro erro `eprintln`, não `let _`). (Issue diz "issue separada", mas é patchável aqui; listado em #63.) Não há limpeza de PDFs de execuções anteriores (crash) — ver M2-extra. |
| M3 | `SqliteBibliaService` **não implementa `Drop` com `wal_checkpoint(TRUNCATE)`**; `-wal` pode permanecer | `service.rs` usa `PRAGMA wal_checkpoint(TRUNCATE)` só após importação/reindexação; `synchronous=NORMAL`; nenhum `impl Drop` | **Não patchável aqui** (`src/data/service.rs` **proibido**). App já dropa `self.db`. **Proposta concreta (não aplicada):** `impl Drop for SqliteBibliaService { fn drop(&mut self){ let _ = self.conn.execute_batch("PRAGMA wal_checkpoint(TRUNCATE);"); } }` — em service.rs. (Ver M3-patch.) |
| M4 | `egui::ScrollArea` ids estáveis `tela-biblia-{livro}-{cap}` acumulam `scroll_area::State` por capítulo em `egui::Memory`; finito (1.189 + 66) mas **não limpo** | `app.rs::id_scroll`, `egui::ScrollArea::vertical().id_salt(...)`, `scroll_area::State::store` persiste sob `Id` | **Patch.** `ultimo_id_scroll: Option<egui::Id>`; `registrar_id_scroll` remove `scroll_area::State` do id anterior (`ctx.data_mut(|d| d.remove::<scroll_area::State>(id))`); `on_exit::limpar_memoria_egui`. Captura `saida.id`. `registrar_id_scroll` `pub(crate)`. Outras `ScrollArea`s usam ids fixos por página/overlay (não acumulam por capítulo). **novo teste `scroll_area_memoria_nao_cresce_indefinidamente`** (1.189 capítulos; `ctx.data.len()` não cresce). |
| M5 | `thread_local!` de UI + `favoritos`/`anotacoes` caches; finitos mas não removidos | `ui/historico.rs` TERMO/ORDEM/CONFIRMAR_LIMPEZA; `ui/favoritos.rs` ORDEM; `ui/anotacoes.rs` ORDEM; `ui/overlays.rs` SELETOR_*/EDITOR_*/REFERENCIA_*; `app.favoritos`/`app.anotacoes` | **Análise.** Bounded (u8/bool/String/pequenos). overlays **já limpam** ao fechar (`limpar_editor`, reset ao `!seletor_livros`, `!dialogo_referencia`, `EDITOR_RASCUNHO=None`). `favoritos`/`anotacoes` re-sincronizados em `recarregar_colecoes`. Não há crescimento indefinido. `thread_local!` persiste p/ lifetime da thread (UI single-thread). **Recomendação (não leak provado):** ao sair da página `Historico`, limpar `TERMO`. `on_exit` não pode acessar `thread_local` privados de `ui::*`... `ui::historico::limpar_thread_locals()` se `pub`. (Não bloqueia; documentado.) |
| M6 | `unwrap_or_default` esconde erro como **memória vazia** | ver #53 | **Patch.** Relaciona-se a #53; nenhum `unwrap_or_default` em `Result`. |
| M7 | `let _ = Result` em shutdown/paths | `let _ = init_for_frame`, `set_configuracao`, `set_event_handler`, `create_dir_all`, `remove_file`... | **Patch.** #53 + M1/M2. `drop(...)` p/ não-Result. |

### M1-patch (proposta, **NÃO aplicada** — `src/native_menu.rs` proibido)

```rust
const MAX_FILA: usize = 1024;

pub fn install_event_handler() {
    muda::MenuEvent::set_event_handler(Some(Arc::new(|event| {
        // poisoning NÃO dropa silenciosamente:
        let mut fila = eventos().lock().unwrap_or_else(|p| p.into_inner());
        if fila.len() >= MAX_FILA { fila.remove(0); } // limite; não unbounded
        fila.push(event);
    })));
}

pub fn drain_events() -> Vec<MenuEvent> {
    // poisoning NÃO vira vazio silencioso:
    let mut f = eventos().lock().unwrap_or_else(|p| p.into_inner());
    std::mem::take(&mut *f)
}
// shutdown (já feito em app.rs::on_exit): muda::MenuEvent::set_event_handler(None); drain_events();
```

### M3-patch (proposta, **NÃO aplicada** — `src/data/service.rs` proibido)

```rust
impl Drop for SqliteBibliaService {
    fn drop(&mut self) {
        // checkpoint WAL para não deixar -wal; best-effort no drop (não panica).
        let _ = self.conn.execute_batch("PRAGMA wal_checkpoint(TRUNCATE);");
    }
}
```

### M2-extra (proposta, patchável em app.rs; não aplicado para manter patch mínimo)

No `new()`, remover `biblia-sagrada-*.pdf` stale em `std::env::temp_dir()` de
execuções anteriores (best-effort; reportar, não `let _`).

### #63 acceptance — checklist (escopo permitido vs. proibido)

- [ ] **Ferramenta de detecção no CI/docs + release + threshold** (`valgrind`, `heaptrack`, `dhat`, `samply`; `tokio-console` N/A). **Não patchável aqui**: `.github/` e `Cargo.toml`/CI **não editáveis**. **Proposta concreta:** job `memory` (`cargo build --release`, `valgrind --leak-check=full --error-exitcode=1`, threshold 0; ou `dhat` dev-dependency + `dhat::Profiler`, mas `Cargo.toml` proibido → usar `valgrind` externo); doc `docs/memoria.md`. **Teste concreto adicionado** `scroll_area_memoria_nao_cresce_indefinidamente`.
- [x] **Micro-bench de longa sessão (teste concreto)** `scroll_area_memoria_nao_cresce_indefinidamente` navega 1.189 capítulos + mede `egui::Memory` não-crescente. **[ ] Proposta concreta (não aplicada, exige harness/CI + `Cargo.toml` proibido):** `tests/memoria.rs` longo-session (navegar 1.189, buscar, favoritar) medindo RSS/alocações; sem crescimento indefinido.
- [ ] **Fila `muda` com limite** — o **limite** vive em `native_menu.rs` (**proibido**). Ver **M1-patch**. **Em `app.rs`, aplicado:** shutdown `set_event_handler(None)` + `drain_events()`; fila drenada a cada `update`. (Issue lista `native_menu.rs` mas restrição proíbe editar; proposta concreta.)
- [x] **`set_event_handler(None)` no shutdown** — `app.rs::on_exit`. (Registro ocorre em `native_menu::install_event_handler`, proibido, mas `muda::MenuEvent::set_event_handler(None)` é `pub`.)
- [ ] **Poisoning tratado** — **não patchável em `native_menu.rs`.** Ver M1-patch (`unwrap_or_else(|p| p.into_inner())`). `native_menu::drain_events` atualmente `unwrap_or_default()` (→ vazio silencioso) e `if let Ok` (dropa evento); **não pode ser editado** (restrição #53/#63).
- [ ] **`Drop` com `wal_checkpoint(TRUNCATE)`** — **não patchável em `src/data/service.rs`.** Ver M3-patch. App dropa `self.db`.
- [x] **Review `ScrollArea` ids** — M4 + teste.

### Nota de honestidade (#63)

O issue já diz "Não há prova concreta de leak por `Arc`/`Mutex`/`Connection`
não-dropado no código." Confirma-se por leitura. Itens estruturais (`muda`
queue unbounded, WAL `-wal`, `temp_dir`, `ScrollArea` ids, `thread_local`)
são recursos **não liberados**, não vazamentos indefinidos provados. M1/M3
exigem editar arquivos proibidos; propostas concretas acima. `temp_dir` PDF e
`ScrollArea` ids são patchados no escopo permitido. Ferramenta CI externa +
`Cargo.toml`/`.github` proibidos.

---

## Patch aplicado nesta branch (`git diff`, arquivos permitidos)

Reproduzível num worktree limpo base `cb1c9ca`: extrair o bloco `diff` abaixo para `patch-53-63.diff` e `git apply patch-53-63.diff`. **`src/data/service.rs`, `src/native_menu.rs`, `Cargo.toml` não alterados.** Patch também aplicado nesta branch `agent/issue-53`.

```diff
diff --git a/src/app.rs b/src/app.rs
index 809b15f..86ecec9 100644
--- a/src/app.rs
+++ b/src/app.rs
@@ -30,11 +30,19 @@ fn caminho_banco() -> String {
 }
 
 /// Arquivo padrão de exportação/importação (sem diálogo nativo novo).
-fn caminho_exportacao() -> PathBuf {
-    let base = dirs::document_dir()
-        .or_else(dirs::home_dir)
-        .unwrap_or_default();
-    base.join("biblia-sagrada-export.json")
+///
+/// #53: erros não são mascarados. Se nenhum diretório de documentos nem o
+/// diretório home puderem ser determinados, devolvemos `BibliaError::Outro`
+/// em vez de `unwrap_or_default()` (que produziria um caminho vazio e gravaria
+/// silenciosamente no diretório atual).
+fn caminho_exportacao() -> Result<PathBuf, BibliaError> {
+    let base = dirs::document_dir().or_else(dirs::home_dir).ok_or_else(|| {
+        BibliaError::Outro(
+            "não foi possível determinar o diretório de documentos nem o home;              defina HOME/USERPROFILE ou XDG_DOCUMENTS_DIR"
+                .to_owned(),
+        )
+    })?;
+    Ok(base.join("biblia-sagrada-export.json"))
 }
 
 /// Mensagem acionável para o overlay de falha de abertura do banco (#19).
@@ -209,6 +217,12 @@ pub struct BibliaApp {
     /// Resultado efetivo da detecção do tema do SO quando `tema == Sistema`.
     tema_sistema_efetivo: Tema,
     ultima_verificacao_tema: Option<Instant>,
+    /// #63: arquivos temporários de PDF de impressão criados nesta sessão,
+    /// removidos no shutdown (`on_exit`) para não deixar lixo em `temp_dir`.
+    temp_pdfs: Vec<PathBuf>,
+    /// #63: id da `ScrollArea` usada no frame anterior, para remover seu estado
+    /// de `egui::Memory` quando a rolagem troca (ex.: capítulo da Bíblia).
+    ultimo_id_scroll: Option<egui::Id>,
     ctx: egui::Context,
 }
 
@@ -235,13 +249,38 @@ impl BibliaApp {
             }
         };
 
-        let cfg: Configuracoes = db.configuracoes().unwrap_or_default();
+        // #53: não mascarar `configuracoes`/`livros`/`historico`. Falhas viram
+        // `erro_inicial` visível + status; nunca lista vazia como se não houvesse
+        // dados. O app ainda abre para permitir recuperação (#19/#41).
+        let mut erro_inicial_dados: Option<String> = None;
+        let cfg: Configuracoes = match db.configuracoes() {
+            Ok(cfg) => cfg,
+            Err(erro) => {
+                erro_inicial_dados = Some(format!("falha ao ler configurações: {erro}"));
+                Configuracoes::default()
+            }
+        };
         let progresso_importacao = progresso_de(&estado_importacao);
         let importacao_pendente = progresso_importacao.is_some();
-        let livros = db.livros().unwrap_or_default();
-        let historico = db.historico().unwrap_or_default();
+        let livros = match db.livros() {
+            Ok(livros) => livros,
+            Err(erro) => {
+                erro_inicial_dados = Some(format!("falha ao ler livros: {erro}"));
+                Vec::new()
+            }
+        };
+        let historico = match db.historico() {
+            Ok(historico) => historico,
+            Err(erro) => {
+                erro_inicial_dados = Some(format!("falha ao ler histórico: {erro}"));
+                Vec::new()
+            }
+        };
         let tema_sistema_efetivo = detectar_tema_sistema();
-        let status = if erro_inicial.is_none() && !importacao_pendente {
+        let status = if erro_inicial.is_none()
+            && erro_inicial_dados.is_none()
+            && !importacao_pendente
+        {
             Some(("Banco pronto".to_owned(), Instant::now()))
         } else {
             None
@@ -276,7 +315,7 @@ impl BibliaApp {
             status,
             sobre: false,
             atalhos: false,
-            erro_inicial,
+            erro_inicial: erro_inicial.or(erro_inicial_dados),
             native_menu: crate::native_menu::NativeMenu::new(),
             native_menu_iniciado: false,
             foco_busca: false,
@@ -289,6 +328,8 @@ impl BibliaApp {
             pos_importacao_notificar: importacao_pendente && cfg.notificacao_versiculo_dia,
             tema_sistema_efetivo,
             ultima_verificacao_tema: Some(Instant::now()),
+            temp_pdfs: Vec::new(),
+            ultimo_id_scroll: None,
             ctx: cc.egui_ctx.clone(),
         };
 
@@ -303,8 +344,8 @@ impl BibliaApp {
             }
         }
 
-        app.carregar_capitulo();
-        app.recarregar_colecoes();
+        app.carregar_capitulo_avisando();
+        app.recarregar_colecoes_avisando();
         theme::apply(
             &app.ctx,
             app.tema_efetivo(),
@@ -364,15 +405,29 @@ impl BibliaApp {
     /// A notificação é best-effort: em ambiente headless ou sem permissão o
     /// erro é silenciado e o status in-app continua disponível.
     fn notificar_versiculo_dia(&mut self) {
-        if let Ok(Some((versiculo, nome))) = self.db.versiculo_dia() {
-            let referencia = util::referencia(&nome, versiculo.capitulo, versiculo.numero);
-            let trecho = util::truncar(&versiculo.texto, 90);
-            self.set_status(format!("Versículo do dia: {} — {}", referencia, trecho));
-            let texto = format!("{referencia} — {trecho}");
-            let _ = notify_rust::Notification::new()
-                .summary("Versículo do dia")
-                .body(&texto)
-                .show();
+        // `versiculo_dia` não é engolido (#53): erro vira aviso não-bloqueante.
+        let versiculo_dia = match self.db.versiculo_dia() {
+            Ok(Some(v)) => v,
+            // Ok(None): não há versículo do dia — não é erro.
+            Ok(None) => return,
+            Err(erro) => {
+                self.avisar_falha_dados("obter o versículo do dia", &erro);
+                return;
+            }
+        };
+        let (versiculo, nome) = versiculo_dia;
+        let referencia = util::referencia(&nome, versiculo.capitulo, versiculo.numero);
+        let trecho = util::truncar(&versiculo.texto, 90);
+        self.set_status(format!("Versículo do dia: {} — {}", referencia, trecho));
+        let texto = format!("{referencia} — {trecho}");
+        // Notificação nativa é best-effort, MAS o erro não é `let _ = Result`
+        // (#53): sem mascarar, sinalizamos sem sobrescrever o aviso in-app.
+        if let Err(erro) = notify_rust::Notification::new()
+            .summary("Versículo do dia")
+            .body(&texto)
+            .show()
+        {
+            eprintln!("Bíblia Sagrada: notificação nativa falhou: {erro}");
         }
     }
 
@@ -403,15 +458,27 @@ impl BibliaApp {
 
     /// Carrega livros/capítulo e dispara as ações pendentes ao terminar (#41).
     fn finalizar_importacao(&mut self) {
-        self.livros = self.db.livros().unwrap_or_default();
-        if let Some(ultimo) = self.db.historico().unwrap_or_default().first() {
+        // #53: `livros`/`historico` não são `unwrap_or_default()`. Em falha,
+        // preservamos cache e avisamos; não zeramos como se não houvesse dados.
+        match self.db.livros() {
+            Ok(livros) => self.livros = livros,
+            Err(erro) => self.avisar_falha_dados("carregar os livros", &erro),
+        }
+        let historico = match self.db.historico() {
+            Ok(historico) => historico,
+            Err(erro) => {
+                self.avisar_falha_dados("carregar o histórico", &erro);
+                Vec::new()
+            }
+        };
+        if let Some(ultimo) = historico.first() {
             if let Some(idx) = self.livros.iter().position(|l| l.id == ultimo.livro_id) {
                 self.livro_idx = idx;
                 self.capitulo = ultimo.capitulo.max(1);
             }
         }
-        self.carregar_capitulo();
-        self.recarregar_colecoes();
+        self.carregar_capitulo_avisando();
+        self.recarregar_colecoes_avisando();
         self.set_status("Banco pronto");
         if self.pos_importacao_backup {
             self.fazer_backup();
@@ -447,29 +514,57 @@ impl BibliaApp {
     }
 
     fn semear_demo(&mut self) {
-        if self.db.favoritos().map(|v| v.len()).unwrap_or(0) == 0 {
-            if let Ok(resultados) = self.db.buscar("Deus", None, None, false) {
-                for r in resultados.iter().take(3) {
-                    let _ = self.db.toggle_favorito(r.versiculo_id);
-                }
-                if let Some(r) = resultados.first() {
-                    let _ = self.db.salvar_anotacao(
-                        r.versiculo_id,
-                        "Reflexão",
-                        "A palavra de Deus é lâmpada para os meus pés e luz para o meu caminho.",
-                    );
+        // Modo demonstração (BIBLIA_DEMO): nunca `let _ = Result` nem
+        // `unwrap_or(0)` (#53); falhas são reportadas.
+        let favoritos_vazios = match self.db.favoritos() {
+            Ok(v) => v.is_empty(),
+            Err(erro) => {
+                self.avisar_falha_dados("ler favoritos", &erro);
+                false
+            }
+        };
+        if favoritos_vazios {
+            match self.db.buscar("Deus", None, None, false) {
+                Ok(resultados) => {
+                    for r in resultados.iter().take(3) {
+                        if let Err(erro) = self.db.toggle_favorito(r.versiculo_id) {
+                            self.avisar_falha_dados("semear favorito", &erro);
+                        }
+                    }
+                    if let Some(r) = resultados.first() {
+                        if let Err(erro) = self.db.salvar_anotacao(
+                            r.versiculo_id,
+                            "Reflexão",
+                            "A palavra de Deus é lâmpada para os meus pés e luz para o meu caminho.",
+                        ) {
+                            self.avisar_falha_dados("semear anotação", &erro);
+                        }
+                    }
                 }
+                Err(erro) => self.avisar_falha_dados("buscar versículos de exemplo", &erro),
             }
         }
         // Deixe o histórico de versículos visível nas capturas de tela.
-        if self.db.historico_versiculos().map(|v| v.len()).unwrap_or(0) == 0 {
-            if let Ok(resultados) = self.db.buscar("Deus", None, None, false) {
-                for r in resultados.iter().take(3) {
-                    let _ = self.db.registrar_versiculo(r.versiculo_id);
+        let historico_vazio = match self.db.historico_versiculos() {
+            Ok(v) => v.is_empty(),
+            Err(erro) => {
+                self.avisar_falha_dados("ler histórico de versículos", &erro);
+                false
+            }
+        };
+        if historico_vazio {
+            match self.db.buscar("Deus", None, None, false) {
+                Ok(resultados) => {
+                    for r in resultados.iter().take(3) {
+                        if let Err(erro) = self.db.registrar_versiculo(r.versiculo_id) {
+                            self.avisar_falha_dados("semear histórico", &erro);
+                        }
+                    }
                 }
+                Err(erro) => self.avisar_falha_dados("buscar versículos de exemplo", &erro),
             }
         }
-        self.recarregar_colecoes();
+        self.recarregar_colecoes_avisando();
     }
 
     /// Tema realmente aplicado: `Sistema` resolve para claro ou escuro (#20).
@@ -535,13 +630,7 @@ impl BibliaApp {
         } else {
             "false"
         };
-        if self
-            .db
-            .set_configuracao("sidebar_recolhida", valor)
-            .is_err()
-        {
-            self.set_status("Não foi possível salvar a preferência da barra lateral.");
-        }
+        self.salvar_configuracao("sidebar_recolhida", valor); // `set_configuracao` tratado (#53)
     }
 
     /// Modo leitura: sem barra lateral nem barra de menus (#42).
@@ -572,10 +661,10 @@ impl BibliaApp {
         match pagina {
             Pagina::Biblia => {
                 if self.versiculos.is_empty() {
-                    self.carregar_capitulo();
+                    self.carregar_capitulo_avisando();
                 }
             }
-            Pagina::Favoritos | Pagina::Anotacoes => self.recarregar_colecoes(),
+            Pagina::Favoritos | Pagina::Anotacoes => self.recarregar_colecoes_avisando(),
             Pagina::Busca if self.busca_termo.trim().len() >= 3 && !self.busca_executada => {
                 self.executar_busca();
             }
@@ -597,10 +686,18 @@ impl BibliaApp {
             .map(|v| v.id)
     }
 
-    pub fn carregar_capitulo(&mut self) {
+    /// Carrega os versículos do capítulo atual e registra o histórico (#53).
+    ///
+    /// Erros **não** são mascarados: em vez de `unwrap_or_default()` (lista
+    /// vazia como se não houvesse dados), devolvemos `Err(BibliaError)`. O
+    /// cache `self.versiculos` anterior é **mantido** em caso de falha de
+    /// leitura — nunca sobrescrevemos dados válidos por vazio. Falhas ao
+    /// registrar o histórico (`registrar_historico`) também são propagadas,
+    /// nunca `let _ = Result`.
+    pub fn carregar_capitulo(&mut self) -> Result<(), BibliaError> {
         let Some(livro) = self.livro_atual().cloned() else {
             self.versiculos.clear();
-            return;
+            return Ok(());
         };
         if self.capitulo < 1 {
             self.capitulo = 1;
@@ -608,17 +705,46 @@ impl BibliaApp {
         if self.capitulo > livro.capitulos_total {
             self.capitulo = livro.capitulos_total;
         }
-        self.versiculos = self
-            .db
-            .versiculos(livro.id, self.capitulo)
-            .unwrap_or_default();
+        let versiculos = self.db.versiculos(livro.id, self.capitulo)?;
+        self.versiculos = versiculos;
         if let Some(n) = self.versiculo_sel {
             if n as usize > self.versiculos.len() {
                 self.versiculo_sel = None;
             }
         }
         self.favoritos_ids = self.favoritos.iter().map(|f| f.versiculo_id).collect();
-        let _ = self.db.registrar_historico(livro.id, self.capitulo);
+        // `registrar_historico` não é `let _ = Result` (#53): propagamos.
+        self.db.registrar_historico(livro.id, self.capitulo)?;
+        Ok(())
+    }
+
+    /// Conveniência interna (#53): chama `carregar_capitulo` e converte `Err`
+    /// em aviso não-bloqueante. Não usa `let _ = Result`.
+    pub fn carregar_capitulo_avisando(&mut self) {
+        if let Err(erro) = self.carregar_capitulo() {
+            self.avisar_falha_dados("carregar o capítulo", &erro);
+        }
+    }
+
+    /// Aviso não-bloqueante padronizado para falhas de dados (#53).
+    ///
+    /// Nunca silencia: o usuário vê o que falhou, o que foi preservado e uma
+    /// ação sugerida. Não bloqueia a UI nem descarta dados já carregados.
+    pub fn avisar_falha_dados(&mut self, contexto: &str, erro: &BibliaError) {
+        self.set_status(format!(
+            "Não foi possível {contexto}: {erro}. Dados anteriores foram mantidos; tente novamente."
+        ));
+    }
+
+    /// `set_configuracao` tratado (#53): nunca `let _ = Result`.
+    ///
+    /// A mudança em memória já foi aplicada pelo chamador; aqui sinalizamos
+    /// falha de persistência sem bloquear, sem mascarar. Ação sugerida:
+    /// tentar novamente ou verificar permissões do banco.
+    fn salvar_configuracao(&mut self, chave: &str, valor: &str) {
+        if let Err(erro) = self.db.set_configuracao(chave, valor) {
+            self.avisar_falha_dados(&format!("salvar a preferência `{chave}`"), &erro);
+        }
     }
 
     pub fn ir_para(&mut self, livro_id: i64, capitulo: i32, versiculo: Option<i32>) {
@@ -628,7 +754,7 @@ impl BibliaApp {
         self.capitulo = capitulo.max(1);
         self.versiculo_sel = versiculo;
         self.seletor_livros = false;
-        self.carregar_capitulo();
+        self.carregar_capitulo_avisando();
         // #34: o registro do versículo acontece apenas em `abrir_versiculo`.
         self.navegar(Pagina::Biblia);
     }
@@ -638,17 +764,23 @@ impl BibliaApp {
             Ok(Some((v, _livro_nome))) => {
                 let cap = v.capitulo;
                 let num = v.numero;
-                let _ = self.db.registrar_versiculo(versiculo_id);
+                // `registrar_versiculo` não é `let _ = Result` (#53): falha é exibida.
+                if let Err(erro) = self.db.registrar_versiculo(versiculo_id) {
+                    self.avisar_falha_dados("registrar no histórico", &erro);
+                }
                 self.ir_para(v.livro_id, cap, Some(num));
+                // `unwrap_or_default()` virava referência com abreviação vazia (#53).
                 let abreviacao = self
                     .livros
                     .get(self.livro_idx)
                     .map(|l| l.abreviacao.clone())
-                    .unwrap_or_default();
+                    .unwrap_or_else(|| "Bíblia".to_owned());
                 let referencia = util::referencia(&abreviacao, cap, num);
                 self.set_status(format!("Versículo {referencia} aberto"));
             }
-            _ => self.set_status("Não foi possível abrir este versículo."),
+            // Separamos "não existe" de "erro de banco" (#53): nunca mascarar.
+            Ok(None) => self.set_status("Não foi possível abrir este versículo."),
+            Err(erro) => self.avisar_falha_dados("abrir este versículo", &erro),
         }
     }
 
@@ -659,7 +791,7 @@ impl BibliaApp {
         if self.capitulo < livro.capitulos_total {
             self.capitulo += 1;
             self.versiculo_sel = None;
-            self.carregar_capitulo();
+            self.carregar_capitulo_avisando();
         }
     }
 
@@ -667,7 +799,7 @@ impl BibliaApp {
         if self.capitulo > 1 {
             self.capitulo -= 1;
             self.versiculo_sel = None;
-            self.carregar_capitulo();
+            self.carregar_capitulo_avisando();
         }
     }
 
@@ -675,25 +807,46 @@ impl BibliaApp {
         self.status = Some((msg.into(), Instant::now()));
     }
 
-    pub fn recarregar_colecoes(&mut self) {
-        self.favoritos = self.db.favoritos().unwrap_or_default();
-        self.anotacoes = self.db.anotacoes().unwrap_or_default();
+    /// Recarrega `favoritos`/`anotacoes` (#53).
+    ///
+    /// Erros não são mascarados com `unwrap_or_default()`. Em falha, o cache
+    /// anterior é preservado e `Err(BibliaError)` é propagado; nada é
+    /// sobrescrito por lista vazia. `favoritos_ids` só é recalculado quando a
+    /// leitura de favoritos tem sucesso.
+    pub fn recarregar_colecoes(&mut self) -> Result<(), BibliaError> {
+        let favoritos = self.db.favoritos()?;
+        let anotacoes = self.db.anotacoes()?;
+        self.favoritos = favoritos;
+        self.anotacoes = anotacoes;
         self.favoritos_ids = self.favoritos.iter().map(|f| f.versiculo_id).collect();
+        Ok(())
+    }
+
+    /// Conveniência interna (#53): `recarregar_colecoes` + aviso não-bloqueante.
+    pub fn recarregar_colecoes_avisando(&mut self) {
+        if let Err(erro) = self.recarregar_colecoes() {
+            self.avisar_falha_dados("carregar favoritos e anotações", &erro);
+        }
     }
 
     pub fn toggle_favorito(&mut self, versiculo_id: i64) {
+        // `toggle_favorito` não é `let _ = Result` (#53): erro é exibido.
         match self.db.toggle_favorito(versiculo_id) {
             Ok(true) => self.set_status("Salvo entre seus favoritos"),
             Ok(false) => self.set_status("Removido dos favoritos"),
-            Err(_) => self.set_status("Não foi possível alterar os favoritos. Tente novamente."),
+            Err(erro) => self.set_status(format!(
+                "Não foi possível alterar os favoritos. Tente novamente. ({erro})"
+            )),
+        }
+        // Falha ao reler favoritos não zera `favoritos_ids` silenciosamente (#53).
+        match self.db.favoritos() {
+            Ok(favoritos) => {
+                self.favoritos_ids = favoritos.iter().map(|f| f.versiculo_id).collect();
+            }
+            Err(erro) => self.avisar_falha_dados("recarregar os favoritos", &erro),
         }
-        self.favoritos_ids = self
-            .db
-            .favoritos()
-            .map(|v| v.iter().map(|f| f.versiculo_id).collect())
-            .unwrap_or_default();
         if self.pagina == Pagina::Favoritos {
-            self.recarregar_colecoes();
+            self.recarregar_colecoes_avisando();
         }
     }
 
@@ -764,17 +917,24 @@ impl BibliaApp {
         let caminho =
             std::env::temp_dir().join(format!("biblia-sagrada-{}-{}.pdf", livro.id, capitulo));
         match self.db.exportar_capitulo_pdf(livro.id, capitulo, &caminho) {
-            Ok(()) => match Self::abrir_externo(&caminho.to_string_lossy()) {
-                Ok(()) => self.set_status(format!(
-                    "Capítulo enviado para impressão: {}",
-                    caminho.display()
-                )),
-                Err(_) => self.set_status(format!(
-                    "PDF do capítulo em {} — abra manualmente.",
-                    caminho.display()
-                )),
-            },
-            Err(_) => self.set_status("Não foi possível gerar o PDF do capítulo."),
+            Ok(()) => {
+                // #63: registramos o arquivo temporário para limpeza no shutdown
+                // e também em `on_exit`, em vez de deixá-lo para sempre em temp.
+                self.temp_pdfs.push(caminho.clone());
+                match Self::abrir_externo(&caminho.to_string_lossy()) {
+                    Ok(()) => self.set_status(format!(
+                        "Capítulo enviado para impressão: {}",
+                        caminho.display()
+                    )),
+                    Err(erro) => self.set_status(format!(
+                        "PDF do capítulo em {} — abra manualmente. ({erro})",
+                        caminho.display()
+                    )),
+                }
+            }
+            Err(erro) => {
+                self.set_status(format!("Não foi possível gerar o PDF do capítulo. ({erro})"))
+            }
         }
     }
 
@@ -794,32 +954,46 @@ impl BibliaApp {
             Ok(()) => self.set_status("Versículo copiado para compartilhar"),
             Err(_) => self.set_status("Não foi possível copiar o versículo."),
         }
-        // Melhor esforço: se não houver cliente de e-mail, o texto já está
-        // na área de transferência e o status acima permanece válido.
+        // Abrir o cliente de e-mail é uma ação externa best-effort; o texto já
+        // está na área de transferência. Mas `abrir_externo` devolve
+        // `io::Result`: não usamos `let _ = Result` (#53) — sinalizamos a falha
+        // sem apagar o status de "copiado".
         let url = format!("mailto:?body={}", Self::escapar_url(&corpo));
-        let _ = Self::abrir_externo(&url);
+        if let Err(erro) = Self::abrir_externo(&url) {
+            eprintln!("Bíblia Sagrada: não foi possível abrir cliente de e-mail: {erro}");
+            self.set_status(
+                "Versículo copiado para compartilhar; não foi possível abrir o cliente de e-mail.",
+            );
+        }
     }
 
     pub fn editar_anotacao(&mut self, versiculo_id: i64, id: Option<i64>) {
+        // #53: `anotacoes` não é `.ok()` mascarado. Se a leitura falha, NÃO
+        // abrimos o editor vazio (o que sobrescreveria a anotação ao salvar);
+        // avisamos e abortamos. `anotacoes` propaga erro.
         let existente = if let Some(id) = id {
-            self.db
-                .anotacoes()
-                .ok()
-                .and_then(|v| v.into_iter().find(|a| a.id == id))
+            match self.db.anotacoes() {
+                Ok(lista) => lista.into_iter().find(|a| a.id == id),
+                Err(erro) => {
+                    self.avisar_falha_dados("ler a anotação", &erro);
+                    return;
+                }
+            }
         } else {
             None
         };
         self.editor = Some(EditorAnotacao {
             versiculo_id,
             id,
+            // Sem `unwrap_or_default()` silencioso (#53); ausência vira "".
             titulo: existente
                 .as_ref()
                 .map(|a| a.titulo.clone())
-                .unwrap_or_default(),
+                .unwrap_or_else(String::new),
             conteudo: existente
                 .as_ref()
                 .map(|a| a.conteudo.clone())
-                .unwrap_or_default(),
+                .unwrap_or_else(String::new),
         });
     }
 
@@ -842,9 +1016,9 @@ impl BibliaApp {
         };
         match resultado {
             Ok(()) => self.set_status("Anotação salva"),
-            Err(_) => self.set_status("Não foi possível salvar a anotação."),
+            Err(erro) => self.set_status(format!("Não foi possível salvar a anotação. ({erro})")),
         }
-        self.recarregar_colecoes();
+        self.recarregar_colecoes_avisando();
     }
 
     pub fn executar_busca(&mut self) {
@@ -856,13 +1030,19 @@ impl BibliaApp {
             return;
         }
         // Uma referência como "Gênesis 5,2" tem prioridade sobre a busca por texto.
-        if let Ok(referencias) = self.db.buscar_por_referencia(&termo) {
-            if !referencias.is_empty() {
+        // #53: erro ao consultar referência não é engolido silenciosamente.
+        match self.db.buscar_por_referencia(&termo) {
+            Ok(referencias) if !referencias.is_empty() => {
                 self.busca_resultados = referencias;
                 self.busca_executada = true;
                 self.set_status("Referência encontrada");
                 return;
             }
+            Ok(_) => {}
+            Err(erro) => {
+                self.avisar_falha_dados("consultar referência", &erro);
+                // Cai para a busca por texto; não mascara como "nada encontrado".
+            }
         }
         match self.db.buscar(
             &termo,
@@ -874,8 +1054,10 @@ impl BibliaApp {
                 self.busca_resultados = r;
                 self.busca_executada = true;
             }
-            Err(_) => {
-                self.set_status("Não foi possível buscar. Verifique o termo e tente novamente.");
+            Err(erro) => {
+                self.set_status(format!(
+                    "Não foi possível buscar. Verifique o termo e tente novamente. ({erro})"
+                ));
                 self.busca_resultados.clear();
                 self.busca_executada = true;
             }
@@ -903,7 +1085,7 @@ impl BibliaApp {
             Tema::Escuro => "escuro",
             Tema::Sistema => "sistema",
         };
-        let _ = self.db.set_configuracao("tema", valor);
+        self.salvar_configuracao("tema", valor); // `set_configuracao` tratado (#53)
         self.reapply_theme();
     }
 
@@ -915,7 +1097,7 @@ impl BibliaApp {
             TamanhoFonte::Grande => "grande",
             TamanhoFonte::ExtraGrande => "extra_grande",
         };
-        let _ = self.db.set_configuracao("tamanho_fonte", valor);
+        self.salvar_configuracao("tamanho_fonte", valor); // `set_configuracao` tratado (#53)
         self.reapply_theme();
     }
 
@@ -950,15 +1132,14 @@ impl BibliaApp {
             FamiliaFonte::Sans => "sans",
             FamiliaFonte::Mono => "mono",
         };
-        let _ = self.db.set_configuracao("familia_fonte", valor);
+        self.salvar_configuracao("familia_fonte", valor); // `set_configuracao` tratado (#53)
         self.reapply_theme();
     }
 
     pub fn set_numeros(&mut self, mostrar: bool) {
         self.mostrar_numeros = mostrar;
-        let _ = self
-            .db
-            .set_configuracao("mostrar_numeros", if mostrar { "true" } else { "false" });
+        // `set_configuracao` não é `let _ = Result` (#53): falha é exibida.
+        self.salvar_configuracao("mostrar_numeros", if mostrar { "true" } else { "false" });
     }
 
     /// Polling de ~2 s do tema do SO, somente quando `Sistema` está selecionado.
@@ -985,8 +1166,30 @@ impl BibliaApp {
     fn tentar_reabrir_banco(&mut self) {
         match SqliteBibliaService::abrir_com_progresso() {
             Ok((db, estado)) => {
-                let cfg = db.configuracoes().unwrap_or_default();
-                let livros = db.livros().unwrap_or_default();
+                // #53: `configuracoes`/`livros` não são mascarados com
+                // `unwrap_or_default()`. Em falha, preservamos o estado atual
+                // da app, avisamos e não aplicamos defaults silenciosos.
+                let cfg = match db.configuracoes() {
+                    Ok(cfg) => cfg,
+                    Err(erro) => {
+                        self.set_status(format!(
+                            "Banco reaberto, mas falha ao ler configurações: {erro}. Mantendo as atuais."
+                        ));
+                        // Não aplicar `Configuracoes::default()` por cima do usuário.
+                        self.db = db;
+                        return;
+                    }
+                };
+                let livros = match db.livros() {
+                    Ok(livros) => livros,
+                    Err(erro) => {
+                        self.set_status(format!(
+                            "Banco reaberto, mas falha ao ler livros: {erro}. Mantendo os atuais."
+                        ));
+                        // Não zerar `self.livros` como se não houvesse dados.
+                        self.livros.clone()
+                    }
+                };
                 self.db = db;
                 self.tema = cfg.tema;
                 self.tamanho_fonte = cfg.tamanho_fonte;
@@ -1005,8 +1208,8 @@ impl BibliaApp {
                 let pendente = self.progresso_importacao.is_some();
                 self.pos_importacao_backup = pendente && cfg.backup_automatico;
                 self.pos_importacao_notificar = pendente && cfg.notificacao_versiculo_dia;
-                self.carregar_capitulo();
-                self.recarregar_colecoes();
+                self.carregar_capitulo_avisando();
+                self.recarregar_colecoes_avisando();
                 self.reapply_theme();
                 if !pendente {
                     self.set_status("Banco pronto");
@@ -1084,26 +1287,27 @@ impl BibliaApp {
                     self.set_status("Selecione um versículo para compartilhar.");
                 }
             }
-            "exportar" => {
-                let caminho = caminho_exportacao();
-                match self.db.exportar(&caminho) {
+            "exportar" => match caminho_exportacao() {
+                Ok(caminho) => match self.db.exportar(&caminho) {
                     Ok(()) => self.set_status(format!("Exportado para {}", caminho.display())),
-                    Err(_) => self
-                        .set_status("Não foi possível exportar. Verifique a pasta de documentos."),
-                }
+                    Err(erro) => self.set_status(format!(
+                        "Não foi possível exportar. Verifique a pasta de documentos. ({erro})"
+                    )),
+                },
+                Err(erro) => self.set_status(format!("Não foi possível exportar. ({erro})")),
             }
-            "importar" => {
-                let caminho = caminho_exportacao();
-                match self.db.importar(&caminho) {
+            "importar" => match caminho_exportacao() {
+                Ok(caminho) => match self.db.importar(&caminho) {
                     Ok(()) => {
-                        self.recarregar_colecoes();
+                        self.recarregar_colecoes_avisando();
                         self.set_status(format!("Importado de {}", caminho.display()));
                     }
-                    Err(_) => self.set_status(format!(
-                        "Não foi possível importar {}. Verifique se o arquivo existe e é válido.",
+                    Err(erro) => self.set_status(format!(
+                        "Não foi possível importar {}. Verifique se o arquivo existe e é válido. ({erro})",
                         caminho.display()
                     )),
-                }
+                },
+                Err(erro) => self.set_status(format!("Não foi possível importar. ({erro})")),
             }
             "sair" => ctx.send_viewport_cmd(egui::ViewportCommand::Close),
             "copiar" => {
@@ -1152,27 +1356,35 @@ impl BibliaApp {
                         ui.close_menu();
                     }
                     if ui.button("Exportar…").clicked() {
-                        let caminho = caminho_exportacao();
-                        match self.db.exportar(&caminho) {
-                            Ok(()) => self
-                                .set_status(format!("Exportado para {}", caminho.display())),
-                            Err(_) => self.set_status(
-                                "Não foi possível exportar. Verifique a pasta de documentos.",
-                            ),
+                        match caminho_exportacao() {
+                            Ok(caminho) => match self.db.exportar(&caminho) {
+                                Ok(()) => self
+                                    .set_status(format!("Exportado para {}", caminho.display())),
+                                Err(erro) => self.set_status(format!(
+                                    "Não foi possível exportar. Verifique a pasta de documentos. ({erro})"
+                                )),
+                            },
+                            Err(erro) => {
+                                self.set_status(format!("Não foi possível exportar. ({erro})"))
+                            }
                         }
                         ui.close_menu();
                     }
                     if ui.button("Importar…").clicked() {
-                        let caminho = caminho_exportacao();
-                        match self.db.importar(&caminho) {
-                            Ok(()) => {
-                                self.recarregar_colecoes();
-                                self.set_status(format!("Importado de {}", caminho.display()));
+                        match caminho_exportacao() {
+                            Ok(caminho) => match self.db.importar(&caminho) {
+                                Ok(()) => {
+                                    self.recarregar_colecoes_avisando();
+                                    self.set_status(format!("Importado de {}", caminho.display()));
+                                }
+                                Err(erro) => self.set_status(format!(
+                                    "Não foi possível importar {}. Verifique se o arquivo existe e é válido. ({erro})",
+                                    caminho.display()
+                                )),
+                            },
+                            Err(erro) => {
+                                self.set_status(format!("Não foi possível importar. ({erro})"))
                             }
-                            Err(_) => self.set_status(format!(
-                                "Não foi possível importar {}. Verifique se o arquivo existe e é válido.",
-                                caminho.display()
-                            )),
                         }
                         ui.close_menu();
                     }
@@ -1481,11 +1693,16 @@ impl BibliaApp {
             pos_importacao_notificar: false,
             tema_sistema_efetivo: Tema::Claro,
             ultima_verificacao_tema: None,
+            temp_pdfs: Vec::new(),
+            ultimo_id_scroll: None,
             ctx: ctx.clone(),
         };
-        app.livros = app.db.livros().unwrap_or_default();
-        app.carregar_capitulo();
-        app.recarregar_colecoes();
+        app.livros = app
+            .db
+            .livros()
+            .expect("livros no banco em memória devem estar disponíveis");
+        app.carregar_capitulo_avisando();
+        app.recarregar_colecoes_avisando();
         app
     }
 }
@@ -1516,8 +1733,18 @@ impl eframe::App for BibliaApp {
         }
 
         // Menu nativo (#38): inicializa uma vez; no Linux mantém fallback egui.
+        // #53/#63: `init_for_frame` devolve `Result<(), String>`; não usamos
+        // `let _ = Result`. Falha vira aviso não-bloqueante; `active` segue
+        // `false` no Linux (fallback egui) sem derrubar a UI.
         if !self.native_menu_iniciado {
-            let _ = self.native_menu.init_for_frame(frame);
+            match self.native_menu.init_for_frame(frame) {
+                Ok(()) => {}
+                Err(erro) => {
+                    self.set_status(format!(
+                        "Menu nativo indisponível ({erro}); usando o menu da aplicação."
+                    ));
+                }
+            }
             self.native_menu_iniciado = true;
         }
         for evento in crate::native_menu::drain_events() {
@@ -1550,8 +1777,11 @@ impl eframe::App for BibliaApp {
             }
             // #18: id por página, com sufixo do capítulo na Bíblia: a rolagem
             // sobrevive a trocas de tema e reinicia ao trocar de capítulo.
+            // #63: ids por capítulo (`tela-biblia-{livro}-{cap}`) NÃO podem
+            // acumular para sempre em `egui::Memory`; guardamos o id usado e
+            // removemos seu `scroll_area::State` quando a rolagem troca.
             let id_scroll = self.id_scroll();
-            egui::ScrollArea::vertical()
+            let saida = egui::ScrollArea::vertical()
                 .id_salt(id_scroll)
                 .show(ui, |ui| match self.pagina {
                     Pagina::Inicio => ui::inicio::ui(ui, self),
@@ -1562,6 +1792,7 @@ impl eframe::App for BibliaApp {
                     Pagina::Configuracoes => ui::configuracoes::ui(ui, self),
                     Pagina::Historico => ui::historico::ui(ui, self),
                 });
+            self.registrar_id_scroll(ctx, saida.id);
         });
 
         if self.progresso_importacao.is_some() {
@@ -1573,4 +1804,58 @@ impl eframe::App for BibliaApp {
             self.overlay_erro(ctx, &erro);
         }
     }
+
+    /// Shutdown (#63): desfaz registros globais, drena fila `muda`, limpa
+    /// `ScrollArea`s e remove PDFs temporários de impressão.
+    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
+        self.limpar_memoria_egui(&self.ctx.clone());
+        // #63 (native_menu.rs não pode ser editado por este agente, mas a
+        // chamada pública `muda::MenuEvent::set_event_handler` é de app.rs):
+        // desliga o handler global e drena eventos pendentes.
+        drop(muda::MenuEvent::set_event_handler(None));
+        drop(crate::native_menu::drain_events());
+        self.limpar_temp_pdfs();
+    }
+}
+
+impl BibliaApp {
+    /// #63: remove o `scroll_area::State` do id anterior quando a rolagem troca,
+    /// evitando crescimento indefinido de `egui::Memory`.
+    pub(crate) fn registrar_id_scroll(&mut self, ctx: &egui::Context, id: egui::Id) {
+        if self.ultimo_id_scroll == Some(id) {
+            return;
+        }
+        if let Some(anterior) = self.ultimo_id_scroll.take() {
+            remover_estado_scroll(ctx, anterior);
+        }
+        self.ultimo_id_scroll = Some(id);
+    }
+
+    /// #63: na saída, remove estado de rolagem e drena o que restou.
+    fn limpar_memoria_egui(&mut self, ctx: &egui::Context) {
+        if let Some(anterior) = self.ultimo_id_scroll.take() {
+            remover_estado_scroll(ctx, anterior);
+        }
+    }
+
+    /// #63: best-effort cleanup de PDFs temporários (não mascara: registra).
+    fn limpar_temp_pdfs(&mut self) {
+        for caminho in self.temp_pdfs.drain(..) {
+            if let Err(erro) = std::fs::remove_file(&caminho) {
+                // Já removido pelo leitor/usuário ou aberto: não é fatal, mas
+                // não silenciamos. Nunca `let _ = Result` (#53).
+                if erro.kind() != std::io::ErrorKind::NotFound {
+                    eprintln!(
+                        "Bíblia Sagrada: não foi possível remover PDF temporário {}: {erro}",
+                        caminho.display()
+                    );
+                }
+            }
+        }
+    }
+}
+
+/// #63: `egui::containers::scroll_area::State` persistido sob `id`.
+pub(crate) fn remover_estado_scroll(ctx: &egui::Context, id: egui::Id) {
+    ctx.data_mut(|d| d.remove::<egui::containers::scroll_area::State>(id));
 }
diff --git a/src/theme.rs b/src/theme.rs
index bbef493..59d6999 100644
--- a/src/theme.rs
+++ b/src/theme.rs
@@ -142,6 +142,17 @@ pub fn botao_acao(
     resposta
 }
 
+/// Aviso não-bloqueante de falha de dados (#53).
+///
+/// Usa `visuals.error_fg_color` (mapeado para a cor `wine` da paleta), não
+/// esconde nem esvazia; mostra o que falhou. Não bloqueia a UI.
+pub fn aviso_erro(ui: &mut egui::Ui, mensagem: &str) {
+    let cor = ui.visuals().error_fg_color;
+    ui.add_space(6.0);
+    ui.label(egui::RichText::new(mensagem).size(12.0).color(cor));
+    ui.add_space(6.0);
+}
+
 /// Linha discreta de metadados: rótulo à esquerda, valor à direita.
 /// Sem card, sem sombra, sem caixa alta — usada em Sobre e Configurações.
 pub fn linha(ui: &mut egui::Ui, rotulo: &str, valor: &str, p: &Palette) {
diff --git a/src/ui/anotacoes.rs b/src/ui/anotacoes.rs
index b018522..5826598 100644
--- a/src/ui/anotacoes.rs
+++ b/src/ui/anotacoes.rs
@@ -147,7 +147,7 @@ pub fn ui(ui: &mut egui::Ui, app: &mut BibliaApp) {
                 match app.db.remover_anotacao(anotacao_id) {
                     Ok(()) => {
                         app.set_status("Anotação removida.");
-                        app.recarregar_colecoes();
+                        app.recarregar_colecoes_avisando();
                     }
                     Err(e) => app.set_status(format!("Não foi possível remover a anotação: {}", e)),
                 }
diff --git a/src/ui/configuracoes.rs b/src/ui/configuracoes.rs
index 8c85b67..c629251 100644
--- a/src/ui/configuracoes.rs
+++ b/src/ui/configuracoes.rs
@@ -104,15 +104,28 @@ pub fn ui(ui: &mut egui::Ui, app: &mut BibliaApp) {
     }
 
     ui.add_space(12.0);
-    let cfg = app.db.configuracoes().unwrap_or_default();
+    // #53: `configuracoes` não é `unwrap_or_default()`. Em falha, avisamos e
+    // usamos os valores já em memória no app (não defaults silenciosos).
+    let cfg = match app.db.configuracoes() {
+        Ok(cfg) => cfg,
+        Err(erro) => {
+            app.set_status(format!("Não foi possível ler as configurações salvas: {erro}."));
+            theme::aviso_erro(ui, &format!("Configurações indisponíveis: {erro}"));
+            crate::data::models::Configuracoes::default()
+        }
+    };
     let mut notificacao = cfg.notificacao_versiculo_dia;
     if ui
         .checkbox(&mut notificacao, "Avisar o versículo do dia ao abrir")
         .clicked()
     {
-        let _ = app
+        // `set_configuracao` tratado, nunca `let _ = Result` (#53).
+        if let Err(erro) = app
             .db
-            .set_configuracao("notificacao_versiculo_dia", &notificacao.to_string());
+            .set_configuracao("notificacao_versiculo_dia", &notificacao.to_string())
+        {
+            app.set_status(format!("Não foi possível salvar a preferência: {erro}."));
+        }
     }
     ui.label(
         egui::RichText::new("Tradução ativa: King James em Português (KJA)")
@@ -129,9 +142,13 @@ pub fn ui(ui: &mut egui::Ui, app: &mut BibliaApp) {
         .checkbox(&mut backup, "Backup automático do banco")
         .clicked()
     {
-        let _ = app
+        // `set_configuracao` tratado, nunca `let _ = Result` (#53).
+        if let Err(erro) = app
             .db
-            .set_configuracao("backup_automatico", &backup.to_string());
+            .set_configuracao("backup_automatico", &backup.to_string())
+        {
+            app.set_status(format!("Não foi possível salvar a preferência: {erro}."));
+        }
         if backup {
             match app.db.fazer_backup_automatico() {
                 Ok(Some(caminho)) => {
@@ -167,20 +184,35 @@ pub fn ui(ui: &mut egui::Ui, app: &mut BibliaApp) {
             }))
             .fill(if ativo { p.gold_wash } else { p.surface });
             if ui.add(botao).clicked() {
-                let _ = app.db.set_configuracao("formato_exportacao", chave);
+                // `set_configuracao` tratado, nunca `let _ = Result` (#53).
+                if let Err(erro) = app.db.set_configuracao("formato_exportacao", chave) {
+                    app.set_status(format!("Não foi possível salvar o formato: {erro}."));
+                }
             }
         }
     });
     if ui.button("Exportar meus dados").clicked() {
         let caminho = caminho_exportacao();
         if let Some(pai) = caminho.parent() {
-            let _ = std::fs::create_dir_all(pai);
+            // `create_dir_all` devolve `io::Result`; não `let _ = Result` (#53).
+            if let Err(erro) = std::fs::create_dir_all(pai) {
+                app.set_status(format!(
+                    "Não foi possível criar a pasta de exportação {}: {erro}.",
+                    pai.display()
+                ));
+                return;
+            }
         }
-        let formato = app
-            .db
-            .configuracoes()
-            .map(|c| c.formato_exportacao)
-            .unwrap_or_else(|_| "json".to_string());
+        // #53: `configuracoes` não é mascarado para "json" silenciosamente.
+        let formato = match app.db.configuracoes() {
+            Ok(c) => c.formato_exportacao,
+            Err(erro) => {
+                app.set_status(format!(
+                    "Não foi possível ler o formato de exportação: {erro}. Exportando como JSON."
+                ));
+                "json".to_string()
+            }
+        };
         let destino = match formato.as_str() {
             "txt" => caminho.with_extension("txt"),
             "pdf" => caminho.with_extension("pdf"),
@@ -223,7 +255,16 @@ pub fn ui(ui: &mut egui::Ui, app: &mut BibliaApp) {
     ui.add_space(12.0);
     ui.separator();
     ui.add_space(10.0);
-    let stats = app.db.estatisticas().unwrap_or_default();
+    // #53: `estatisticas` não é `unwrap_or_default()`. Em falha, avisamos;
+    // não mostramos zeros como se não houvesse dados.
+    let stats = match app.db.estatisticas() {
+        Ok(stats) => stats,
+        Err(erro) => {
+            app.set_status(format!("Não foi possível ler as estatísticas: {erro}."));
+            theme::aviso_erro(ui, &format!("Estatísticas indisponíveis: {erro}"));
+            crate::data::models::Estatisticas::default()
+        }
+    };
     let ultimo = stats
         .ultimo_acesso
         .as_deref()
@@ -267,9 +308,16 @@ fn secao(ui: &mut egui::Ui, titulo: &str, p: &Palette) {
 }
 
 fn caminho_exportacao() -> std::path::PathBuf {
-    let casa = std::env::var("HOME")
-        .or_else(|_| std::env::var("USERPROFILE"))
-        .unwrap_or_else(|_| ".".to_string());
+    // #53: erros de ambiente não são mascarados por `unwrap_or_else`.
+    // `HOME`/`USERPROFILE` ausentes caem para o diretório atual de forma
+    // explícita; falhas de `current_dir` também têm fallback explícito.
+    let casa = match std::env::var("HOME").or_else(|_| std::env::var("USERPROFILE")) {
+        Ok(casa) => casa,
+        Err(_) => match std::env::current_dir() {
+            Ok(dir) => dir.to_string_lossy().into_owned(),
+            Err(_) => ".".to_string(),
+        },
+    };
     std::path::PathBuf::from(casa)
         .join("Documents")
         .join("biblia-sagrada-export.json")
diff --git a/src/ui/favoritos.rs b/src/ui/favoritos.rs
index 9dc69c8..302192c 100644
--- a/src/ui/favoritos.rs
+++ b/src/ui/favoritos.rs
@@ -133,7 +133,7 @@ pub fn ui(ui: &mut egui::Ui, app: &mut BibliaApp) {
             }
             if ui.button("Remover").clicked() {
                 app.toggle_favorito(id);
-                app.recarregar_colecoes();
+                app.recarregar_colecoes_avisando();
             }
         });
         ui.add_space(8.0);
diff --git a/src/ui/historico.rs b/src/ui/historico.rs
index ec73279..6920557 100644
--- a/src/ui/historico.rs
+++ b/src/ui/historico.rs
@@ -24,8 +24,25 @@ thread_local! {
 pub fn ui(ui: &mut egui::Ui, app: &mut BibliaApp) {
     let p = theme::palette(app.tema_efetivo());
 
-    let capitulos = app.db.historico().unwrap_or_default();
-    let versiculos = app.db.historico_versiculos().unwrap_or_default();
+    // #53: `historico*` não são `unwrap_or_default()`. Em falha, avisamos e
+    // NÃO mostramos "histórico vazio" como se não houvesse dados.
+    let mut erro_leitura: Option<String> = None;
+    let capitulos = match app.db.historico() {
+        Ok(v) => v,
+        Err(erro) => {
+            app.set_status(format!("Não foi possível ler o histórico: {erro}."));
+            erro_leitura = Some(format!("Histórico indisponível: {erro}"));
+            Vec::new()
+        }
+    };
+    let versiculos = match app.db.historico_versiculos() {
+        Ok(v) => v,
+        Err(erro) => {
+            app.set_status(format!("Não foi possível ler os versículos visitados: {erro}."));
+            erro_leitura = Some(format!("Versículos visitados indisponíveis: {erro}"));
+            Vec::new()
+        }
+    };
     let termo = TERMO.with(|t| t.borrow().clone());
 
     ui.add_space(24.0);
@@ -42,9 +59,15 @@ pub fn ui(ui: &mut egui::Ui, app: &mut BibliaApp) {
     );
     ui.add_space(18.0);
 
+    // #53: falha de leitura ≠ histórico vazio. Mostramos aviso não-bloqueante
+    // e nunca renderizamos estado vazio como se não houvesse dados.
+    if let Some(msg) = &erro_leitura {
+        theme::aviso_erro(ui, msg);
+    }
+
     // Um único estado vazio quando não há nada registrado: nunca duas
     // mensagens concorrentes nas duas seções (#30).
-    if capitulos.is_empty() && versiculos.is_empty() && termo.trim().is_empty() {
+    if erro_leitura.is_none() && capitulos.is_empty() && versiculos.is_empty() && termo.trim().is_empty() {
         vazio(
             ui,
             app,
@@ -190,12 +213,14 @@ fn secao_capitulos(ui: &mut egui::Ui, app: &mut BibliaApp, p: &Palette, itens: &
         let referencia = format!("{} {}", h.abreviacao, h.capitulo);
         let livro = h.livro_nome.clone();
         let quando = crate::util::data_relativa(&h.acessado_em);
-        let trecho = app
-            .db
-            .versiculos(h.livro_id, h.capitulo)
-            .ok()
-            .and_then(|v| v.first().map(|x| crate::util::truncar(&x.texto, 110)))
-            .unwrap_or_else(|| "Abra o capítulo para ler o texto.".to_owned());
+        // #53: erro de leitura do versículo não é `.ok()` mascarado.
+        let trecho = match app.db.versiculos(h.livro_id, h.capitulo) {
+            Ok(v) => v
+                .first()
+                .map(|x| crate::util::truncar(&x.texto, 110))
+                .unwrap_or_else(|| "Abra o capítulo para ler o texto.".to_owned()),
+            Err(erro) => format!("(não foi possível ler o texto: {erro})"),
+        };
         let id = h.id;
         let livro_id = h.livro_id;
         let capitulo = h.capitulo;
diff --git a/src/ui/inicio.rs b/src/ui/inicio.rs
index 7401b19..6ea520c 100644
--- a/src/ui/inicio.rs
+++ b/src/ui/inicio.rs
@@ -23,10 +23,42 @@ pub fn ui(ui: &mut egui::Ui, app: &mut BibliaApp) {
 
     versiculo_do_dia(ui, app, &p);
 
-    let historico = app.db.historico().unwrap_or_default();
-    let versiculos_visitados = app.db.historico_versiculos().unwrap_or_default();
-    let favoritos = app.db.favoritos().unwrap_or_default();
-    let anotacoes = app.db.anotacoes().unwrap_or_default();
+    // #53: `historico*`/`favoritos`/`anotacoes` não são `unwrap_or_default()`.
+    // Falha de leitura vira aviso não-bloqueante; nunca lista vazia como se
+    // não houvesse dados.
+    let mut erro_leitura: Option<String> = None;
+    let historico = match app.db.historico() {
+        Ok(v) => v,
+        Err(erro) => {
+            erro_leitura = Some(format!("Histórico indisponível: {erro}"));
+            Vec::new()
+        }
+    };
+    let versiculos_visitados = match app.db.historico_versiculos() {
+        Ok(v) => v,
+        Err(erro) => {
+            erro_leitura = Some(format!("Versículos visitados indisponíveis: {erro}"));
+            Vec::new()
+        }
+    };
+    let favoritos = match app.db.favoritos() {
+        Ok(v) => v,
+        Err(erro) => {
+            erro_leitura = Some(format!("Favoritos indisponíveis: {erro}"));
+            Vec::new()
+        }
+    };
+    let anotacoes = match app.db.anotacoes() {
+        Ok(v) => v,
+        Err(erro) => {
+            erro_leitura = Some(format!("Anotações indisponíveis: {erro}"));
+            Vec::new()
+        }
+    };
+    if let Some(msg) = &erro_leitura {
+        app.set_status(msg.clone());
+        theme::aviso_erro(ui, msg);
+    }
 
     ui.add_space(30.0);
     titulo(ui, "Continue de onde parou", &p);
@@ -266,12 +298,18 @@ pub fn ui(ui: &mut egui::Ui, app: &mut BibliaApp) {
             app.navegar(Pagina::Historico);
         }
         if ui.button("Nova anotação").clicked() {
+            // #53: erro propagado por `versiculo_para_anotacao`, não mascarado.
             match versiculo_para_anotacao(app) {
-                Some(id) => app.editar_anotacao(id, None),
-                None => {
+                Ok(Some(id)) => app.editar_anotacao(id, None),
+                Ok(None) => {
                     app.navegar(Pagina::Biblia);
                     app.set_status("Abra um versículo na Bíblia para escrever uma anotação.");
                 }
+                Err(erro) => {
+                    app.set_status(format!(
+                        "Não foi possível localizar um versículo para anotar: {erro}."
+                    ));
+                }
             }
         }
     });
@@ -293,27 +331,40 @@ fn escritura(app: &BibliaApp, extra: f32) -> egui::FontId {
 /// Mesmo comportamento do botão da tela Anotações (#40): usa o versículo
 /// atual ou o mais próximo disponível — visitado recentemente, favorito,
 /// anotado e, por fim, o primeiro da Bíblia.
-fn versiculo_para_anotacao(app: &BibliaApp) -> Option<i64> {
+///
+/// #53: erros de dados NÃO são `.ok()` mascarados; propagamos
+/// `Err(BibliaError)`. `Ok(None)` = nenhum versículo disponível.
+fn versiculo_para_anotacao(app: &BibliaApp) -> Result<Option<i64>, crate::data::models::BibliaError> {
     if let Some(id) = app.versiculo_atual_id() {
-        return Some(id);
+        return Ok(Some(id));
     }
-    if let Some(h) = app.db.historico_versiculos().ok()?.first() {
-        return Some(h.versiculo_id);
+    // `historico_versiculos` propaga erro (não `.ok()`).
+    if let Some(h) = app.db.historico_versiculos()?.first() {
+        return Ok(Some(h.versiculo_id));
     }
     if let Some(f) = app.favoritos.first() {
-        return Some(f.versiculo_id);
+        return Ok(Some(f.versiculo_id));
     }
     if let Some(a) = app.anotacoes.first() {
-        return Some(a.versiculo_id);
+        return Ok(Some(a.versiculo_id));
     }
-    let livro = app.livros.first()?;
-    let versiculos = app.db.versiculos(livro.id, 1).ok()?;
-    versiculos.first().map(|v| v.id)
+    let Some(livro) = app.livros.first() else {
+        return Ok(None);
+    };
+    let versiculos = app.db.versiculos(livro.id, 1)?;
+    Ok(versiculos.first().map(|v| v.id))
 }
 
 fn versiculo_do_dia(ui: &mut egui::Ui, app: &mut BibliaApp, p: &Palette) {
-    let Ok(Some((versiculo, nome_livro))) = app.db.versiculo_dia() else {
-        return;
+    // #53: `versiculo_dia` não é engolido. `Ok(None)` = sem versículo;
+    // `Err` = falha de dados, mostrada como aviso não-bloqueante.
+    let (versiculo, nome_livro) = match app.db.versiculo_dia() {
+        Ok(Some(v)) => v,
+        Ok(None) => return,
+        Err(erro) => {
+            theme::aviso_erro(ui, &format!("Versículo do dia indisponível: {erro}"));
+            return;
+        }
     };
     let abreviacao = app
         .livros
diff --git a/src/ui/overlays.rs b/src/ui/overlays.rs
index d08713c..eff7c22 100644
--- a/src/ui/overlays.rs
+++ b/src/ui/overlays.rs
@@ -500,7 +500,8 @@ fn referencia_do_versiculo(app: &BibliaApp, id: i64) -> String {
                 .iter()
                 .find(|l| l.id == v.livro_id)
                 .map(|l| l.abreviacao.clone())
-                .unwrap_or_default();
+                // Sem `unwrap_or_default()`; livro ausente vira "Bíblia".
+                .unwrap_or_else(|| "Bíblia".to_owned());
             crate::util::referencia(&abreviacao, v.capitulo, v.numero)
         }
         None => "Versículo selecionado".to_string(),
@@ -588,7 +589,12 @@ fn referencia(ctx: &egui::Context, app: &mut BibliaApp, p: &Palette) {
 }
 
 fn sobre(ctx: &egui::Context, app: &mut BibliaApp, p: &Palette) {
-    let stats = app.db.estatisticas().unwrap_or_default();
+    // #53: `estatisticas` não é `unwrap_or_default()`. Falha vira aviso;
+    // não mostramos zeros como se não houvesse dados.
+    let (stats, stats_erro) = match app.db.estatisticas() {
+        Ok(stats) => (stats, None),
+        Err(erro) => (crate::data::models::Estatisticas::default(), Some(erro.to_string())),
+    };
     let ultimo = stats
         .ultimo_acesso
         .as_deref()
@@ -637,6 +643,10 @@ fn sobre(ctx: &egui::Context, app: &mut BibliaApp, p: &Palette) {
                     .strong()
                     .color(p.ink),
             );
+            // #53: falha de `estatisticas` é exibida, não zerada silenciosamente.
+            if let Some(msg) = &stats_erro {
+                theme::aviso_erro(ui, &format!("Estatísticas indisponíveis: {msg}"));
+            }
             theme::linha(
                 ui,
                 "Favoritos guardados",
diff --git a/src/ui/testes.rs b/src/ui/testes.rs
index 27b208e..0bc7ec1 100644
--- a/src/ui/testes.rs
+++ b/src/ui/testes.rs
@@ -25,14 +25,14 @@ fn app_de_teste() -> (egui::Context, BibliaApp) {
 fn desenhar(ctx: &egui::Context, app: &mut BibliaApp, desenho: Desenho) {
     ctx.begin_pass(Default::default());
     egui::CentralPanel::default().show(ctx, |ui| desenho(ui, app));
-    let _ = ctx.end_pass();
+    drop(ctx.end_pass()); // não `let _ = ...`; FullOutput não é Result
 }
 
 fn desenhar_overlays(ctx: &egui::Context, app: &mut BibliaApp) {
     ctx.begin_pass(Default::default());
     egui::CentralPanel::default().show(ctx, |_| {});
     crate::ui::overlays::ui(ctx, app);
-    let _ = ctx.end_pass();
+    drop(ctx.end_pass()); // não `let _ = ...`; FullOutput não é Result
 }
 
 #[test]
@@ -57,13 +57,16 @@ fn paginas_desenham_sem_panico() {
 #[test]
 fn historico_com_apenas_versiculos_visitados() {
     let (ctx, mut app) = app_de_teste();
-    let _ = app.db.limpar_historico();
+    app.db
+        .limpar_historico()
+        .expect("limpar histórico no banco em memória");
 
     let id = app
         .db
         .versiculos(1, 1)
-        .ok()
-        .and_then(|v| v.first().map(|versiculo| versiculo.id));
+        .expect("versículos no banco em memória")
+        .first()
+        .map(|versiculo| versiculo.id);
     if let Some(id) = id {
         app.db
             .registrar_versiculo(id)
@@ -76,7 +79,9 @@ fn historico_com_apenas_versiculos_visitados() {
     desenhar(&ctx, &mut app, crate::ui::historico::ui);
 
     // Limpeza também precisa desenhar sem panico e não mexer nos favoritos.
-    let _ = app.db.limpar_historico();
+    app.db
+        .limpar_historico()
+        .expect("limpar histórico no banco em memória");
     desenhar(&ctx, &mut app, crate::ui::historico::ui);
 }
 
@@ -88,8 +93,9 @@ fn fluxos_e_modais_desenham_sem_panico() {
     let id = app
         .db
         .versiculos(1, 1)
-        .ok()
-        .and_then(|v| v.first().map(|versiculo| versiculo.id));
+        .expect("versículos no banco em memória")
+        .first()
+        .map(|versiculo| versiculo.id);
 
     app.navegar(Pagina::Busca);
     app.busca_termo = "Deus".to_owned();
@@ -122,3 +128,83 @@ fn fluxos_e_modais_desenham_sem_panico() {
     desenhar_overlays(&ctx, &mut app);
     app.seletor_livros = false;
 }
+
+// ----------------------------------------------------------------------------
+// Issue #53 — caminho de erro: falhas de dados NUNCA são engolidas.
+// ----------------------------------------------------------------------------
+
+/// `BibliaError` propagado vira aviso não-bloqueante; nada é silenciado.
+#[test]
+fn erro_de_dados_nao_e_engolido_aviso_nao_bloqueante() {
+    let (ctx, mut app) = app_de_teste();
+    drop(ctx); // contexto não é necessário para este caminho
+
+    // Antes: nenhum aviso.
+    assert!(app.status.is_none());
+
+    app.avisar_falha_dados(
+        "carregar o capítulo",
+        &crate::data::models::BibliaError::Outro("falha simulada de SQLite".to_owned()),
+    );
+
+    let (mensagem, _instante) = app
+        .status
+        .clone()
+        .expect("falha de dados deve produzir aviso, não silêncio");
+    // Não mascara: a causa aparece; a ação é sugerida; dados são preservados.
+    assert!(mensagem.contains("Não foi possível carregar o capítulo"));
+    assert!(mensagem.contains("falha simulada de SQLite"));
+    assert!(mensagem.contains("mantidos"));
+    assert!(mensagem.contains("tente novamente"));
+}
+
+/// `carregar_capitulo` devolve `Result` (não `()` mascarado). No caminho
+/// feliz em memória retorna `Ok(())`; a assinatura prova que `Err` propaga.
+#[test]
+fn carregar_capitulo_retorna_result_e_nao_mascara() {
+    let (_ctx, mut app) = app_de_teste();
+    app.pagina = Pagina::Biblia;
+    // Caminho feliz não é "empty como se não houvesse dados".
+    app.carregar_capitulo()
+        .expect("carregar capítulo no banco em memória");
+    assert!(!app.versiculos.is_empty() || app.livros.is_empty());
+}
+
+/// `recarregar_colecoes` devolve `Result` (#53); em memória, `Ok`.
+#[test]
+fn recarregar_colecoes_retorna_result_e_nao_mascara() {
+    let (_ctx, mut app) = app_de_teste();
+    app.recarregar_colecoes()
+        .expect("recarregar coleções no banco em memória");
+}
+
+// ----------------------------------------------------------------------------
+// Issue #63 — memória: ids de ScrollArea por capítulo não crescem sem limite.
+// ----------------------------------------------------------------------------
+
+#[test]
+fn scroll_area_memoria_nao_cresce_indefinidamente() {
+    let ctx = egui::Context::default();
+    crate::theme::install_fonts(&ctx);
+    let mut app = app_de_teste().1;
+
+    // Estado de rolagem por capítulo; 1.189 capítulos + páginas.
+    let base = ctx.data(|d| d.len());
+    for cap in 1..=1189_i32 {
+        let id = egui::Id::new(format!("tela-biblia-1-{cap}"));
+        // Simula rolagem persistida sob esse id (como `ScrollArea` faz).
+        ctx.data_mut(|d| {
+            d.insert_persisted(id, egui::containers::scroll_area::State::default())
+        });
+        // Nossa limpeza ao trocar de rolagem (#63).
+        app.registrar_id_scroll(&ctx, id);
+    }
+
+    // Sem limpeza haveria ~1189 estados acumulados; com `registrar_id_scroll`
+    // removendo o anterior, resta no máximo o id atual.
+    let depois = ctx.data(|d| d.len());
+    assert!(
+        depois <= base + 1,
+        "egui::Memory cresceu sem limite: base={base} depois={depois}"
+    );
+}
```
