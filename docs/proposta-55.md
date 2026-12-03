# Proposta #55 — Persistência de sessão, janela e estado sem `thread_local!`

**Branch:** `agent/issue-55`
**Escopo respeitado:** só `src/app.rs`, `src/main.rs`, `src/ui/*`.
**NÃO tocados:** `src/data/service.rs`, `src/native_menu.rs`, `Cargo.toml`.
**Feature `eframe/persistence` não é ativada** (não se altera `Cargo.toml`); por
isso a persistência funciona por dois caminhos ao mesmo tempo.

Este documento é a **proposta** caso `src/app.rs` esteja em conflito
(concorrência na árvore de trabalho): descreve exatamente o que muda em
`src/app.rs`, `src/main.rs` e `src/ui/*`. As mudanças também foram aplicadas de
fato nos arquivos; `cargo check`, `cargo clippy --all-targets` e `cargo test`
passam (32 testes).

---

## O que a issue #55 pede e como é satisfeito

### 1. `sidebar_recolhida` lido no startup

- O campo `BibliaApp::sidebar_recolhida` (#42) já era gravado em
  `db.set_configuracao("sidebar_recolhida", …)` em `toggle_sidebar`, **mas
  nunca lido de volta**.
- **Mudança em `src/app.rs`:** `sidebar_recolhida` é incluído no estado de
  sessão `SessaoSalva`, salvo em `eframe::App::save`, e restaurado no startup
  por `aplicar_sessao(...)`, chamado em `BibliaApp::new` (`sessao_restaurada(cc)`).
  `sidebar_recolhida` é lido na inicialização.
- `toggle_sidebar` mantém a escrita no banco (compat. #42); a leitura no
  startup vem da sessão persistida. `src/data/service.rs` **não** é tocado e
  não há leitura crua de chave nova (`Configuracoes` permanece como está).

### 2. `pagina`, `versiculo_sel`, rolagem persistidos

- Novo `#[derive(serde::Serialize, serde::Deserialize)] pub struct SessaoSalva`:
  - `pagina: Pagina` (enum `Pagina` ganha `Serialize/Deserialize` + `Default`)
  - `versiculo_sel: Option<i32>`
  - `rolagem: [f32; 2]`
  - `sidebar_recolhida: bool`
- `Pagina::Inicio` é o `Default`.
- **Rolagem:** `BibliaApp::rolagem: egui::Vec2` é atualizado a cada frame a
  partir de `egui::ScrollArea::show(...).state.offset` (mantendo o `id_salt`
  por página/capítulo de #18). Na restauração, `rolagem_pendente` reaplica
  `ScrollArea::scroll_offset(...)` uma vez no primeiro frame.
- **Restauração:** `BibliaApp::aplicar_sessao(SessaoSalva)`:
  - `pagina` restaurada;
  - `versiculo_sel` validado contra o capítulo já carregado
    (`1 <= n <= versiculos.len()`, senão `None`);
  - `rolagem` restaurada; `rolagem_pendente = Some(...)`.
  - Ordem no `BibliaApp::new`: `carregar_capitulo()` → `recarregar_colecoes()`
    → `aplicar_sessao(...)` (depois disso o capítulo/livro já vem do histórico
    do banco, inalterado).

### 3. `eframe::App::save`

```rust
impl eframe::App for BibliaApp {
    fn save(&mut self, storage: &mut dyn eframe::Storage) {
        let sessao = self.sessao_salva();
        if let Ok(json) = serde_json::to_string(&sessao) {
            storage.set_string(SESSAO_KEY, json); // SESSAO_KEY = "biblia-sagrada.sessao"
        }
        storage.flush();
    }
    ...
}
```

- `BibliaApp::sessao_salva() -> SessaoSalva`.
- Leitura no `new`: `sessao_restaurada(cc)` =
  `cc.storage.and_then(ler_sessao)` …
- `auto_save_interval` não é sobrescrito (padrão eframe).

### 4. Persistência sem `eframe/persistence` (não altera `Cargo.toml`)

O eframe só chama `App::save` e popula `CreationContext::storage` com a feature
`persistence`, que **não** está habilitada. Para a persistência **funcionar**
de qualquer forma, sem tocar `Cargo.toml`:

- `struct ArquivoStorage` (em `src/app.rs`) implementa `eframe::Storage`
  (`get_string`/`set_string`/`flush`) gravando um JSON
  (`BTreeMap<String,String>`).
- Arquivo próprio: `dirs::data_local_dir()/biblia-sagrada/sessao-55.json`.
- `fn on_exit(...)` (chamado pelo eframe no shutdown, com ou sem `persistence`)
  chama `self.save(&mut ArquivoStorage::carregar(...))`.
- `sessao_restaurada` também faz fallback para esse JSON.
- `eframe::glow::Context` é usado no parâmetro de `on_exit` (feature `glow`
  padrão). Sem `unsafe`.

### 5. `NativeOptions` — persistência de janela (`src/main.rs`)

```rust
let persistencia = dirs::data_local_dir().map(|d| d.join("biblia-sagrada").join("eframe"));
eframe::NativeOptions {
    viewport: /* inalterado */,
    persist_window: true,                 // #55
    persistence_path: persistencia,       // Option<PathBuf>
    ..Default::default()
}
```

- `persist_window: true` (já era o padrão, agora explícito): restaura
  tamanho/posição da janela entre execuções (efetivo com `persistence`).
- `persistence_path` aponta para `.../biblia-sagrada/eframe`, ao lado do banco;
  inofensivo sem `persistence`.
- `dirs` já é dependência; `viewport`, título e ícone inalterados.

### 6. `thread_local!` → estado (`BibliaApp::ui`)

- **Novo `crate::ui::EstadoUi`** (`src/ui/mod.rs`, `Default`): todo o estado
  que antes vivia em `thread_local!` migra para `BibliaApp::ui`.
- **Removidos `thread_local!` de** `src/ui/historico.rs`, `src/ui/anotacoes.rs`,
  `src/ui/favoritos.rs`, `src/ui/overlays.rs`.
- Campos migrados:

| módulo | antes (`thread_local!`) | agora (`app.ui.*`) |
|---|---|---|
| historico | `TERMO`, `ORDEM`, `CONFIRMAR_LIMPEZA` | `historico_termo`, `historico_ordem`, `historico_confirmar_limpeza` |
| anotacoes | `ORDEM` | `anotacoes_ordem` |
| favoritos | `ORDEM` | `favoritos_ordem` |
| overlays | `SELETOR_TERMO`, `SELETOR_LIVRO`, `SELETOR_FOCO` | `seletor_termo`, `seletor_livro`, `seletor_foco` |
| overlays | `ERRO_EDITOR`, `EDITOR_SESSAO`, `EDITOR_ORIGINAL`, `EDITOR_RASCUNHO`, `EDITOR_CONFIRMA` | `erro_editor`, `editor_sessao`, `editor_original`, `editor_rascunho`, `editor_confirma` |
| overlays | `REFERENCIA_FOCO`, `ERRO_REFERENCIA` | `referencia_foco`, `erro_referencia` |

- Defaults preservados (`seletor_foco=true`, `referencia_foco=true`, ordens `0`,
  `RascunhoEditor` → `EstadoUi::editor_rascunho`).
- `limpar_editor(ui: &mut EstadoUi)`.
- Ajustes de empréstimo: `app.editor.clone()` (não segurar `app.editor`
  dentro do modal), cópia de valores antes dos closures do egui, para remover
  `Cell`/`RefCell`.
- `BibliaApp::ui` é inicializado em `BibliaApp::new` e `novo_para_teste`.
- `src/native_menu.rs` **não** é tocado; ele já usa `OnceLock` (não
  `thread_local!`). `src/data/service.rs` **não** é tocado.
- Nenhum `thread_local!` restante em `src/app.rs`, `src/main.rs`, `src/ui/*`
  (não havia nenhum em `app.rs`/`main.rs`).

---

## Se `app.rs` conflitar

As mudanças em `src/app.rs` estão isoladas e listadas acima (`Pagina` derives,
`SessaoSalva`, `SESSAO_KEY`, `ArquivoStorage`, `ler_sessao`,
`sessao_restaurada`, `caminho_sessao`, campos `ui`/`rolagem`/`rolagem_pendente`,
construtores, `aplicar_sessao`, `sessao_salva`, `impl eframe::App::save`,
`on_exit`, restauração em `new`, `ScrollArea` em `update`). Numa árvore com
`app.rs` em conflito, aplique este documento; o restante (`src/main.rs`,
`src/ui/*`) não depende de outras partes de `app.rs` além de `BibliaApp::ui` e
`Pagina`, que `src/ui/*` apenas consome. Os `src/ui/*` compilam com um
`BibliaApp` que exponha `pub ui: crate::ui::EstadoUi`.
