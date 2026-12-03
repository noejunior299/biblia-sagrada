# Proposta — issues #60, #61, #64 (P1 + resto)

Branch: `agent/issue-60`. Rust (eframe/egui 0.31 + `muda` 0.22 + SQLite FTS5).
Contrato base: `docs/rust-api-contract.md`. **Não foi rodado `cargo`** (restrição
da tarefa); validação por revisão + `rustfmt` (sintaxe). 

O escopo é grande ("muito"); este documento entrega **o que é P1** (feito no
código) e **lista o resto** (P2/P3, "fasear"), resolvendo conflitos entre os
três issues. Onde os issues conflitam, a resolução está em **Conflitos**.

---

## Resumo executivo

| Issue | P1 (entregue) | Resto (listado) |
|---|---|---|
| **#60** Busca | paginação real `pagina/limite/offset` + `total`; `ORDER BY bm25`; remover `LIMIT 100` silencioso (→ const. + param, `total`); escopo opcional `anotacoes`/`favoritos`; `normalizar` consistente (app + SQL `normalizar` + FTS `unicode61`); testes | escopo combinado matching de conteúdo em anotação no mesmo `buscar_paginado`; NEAR; fallback LIKE relevância; UI de tamanho de página; persistir página; paginar `buscar_anotacoes` distincts |
| **#61** A11y WCAG 2.2 | `widget_info`/rótulos AccessKit; versículos focáveis + teclado; `announce`/live region (status/erros); contraste **WCAG AA testado** + **alto contraste**; escala global **≥200%** + `ALVO_MINIMO`≥44; `reduce_motion`; teclado completo + atalhos documentados | "fasear": checklist a11y no CI; revisão manual de Tab/ordem de foco; atalhos **customizáveis**; `prefers-reduced-motion` do SO; `announce` Assertive para erros; contraste `rule` não-texto 3:1; escala persistida por página; testes `egui_kittest` |
| **#64** Menu `muda` | fila **limitada** `try_push` (`MAX_FILA_MENU`, não cresce); **poisoning tratado + logado** + `clear_poison` + `into_inner`, não descarta silencioso; `set_event_handler(None)` no **shutdown/drop** (`shutdown()`, `Drop`, `Drop for BibliaApp`) | drop policy FIFO vs newest; métrica de eventos descartados; `try_lock` no callback; reuso de `MenuEventReceiver` |

---

## P1 — entregue no código

### #60 `SqliteBibliaService` (src/data/service.rs, src/data/models.rs)

Novos tipos (`src/data/models.rs`):

```rust
pub const LIMITE_BUSCA_PADRAO: u32 = 50;   // era LIMIT 100 silencioso
pub const LIMITE_BUSCA_MAXIMO: u32 = 500;  // clamp; limite==0 = sem limite

pub enum EscopoBusca { Versiculos, Favoritos, Anotacoes, Todos } // default Versiculos

pub struct Paginacao { pub pagina: u32 /*1-based*/, pub limite: u32, pub offset: Option<u32> }
impl Paginacao {
    fn nova(pagina, limite); fn pagina(pagina, limite); fn offset(limite, offset);
    fn sem_limite(); fn limite_efetivo() -> Option<u32>; fn offset_efetivo() -> u32;
}
pub struct ResultadoPagina {
    pub itens: Vec<ResultadoBusca>, pub total: i64,       // total sem paginação
    pub pagina: u32, pub limite: u32, pub offset: u32, pub total_paginas: u32,
}
```

API:

```rust
pub fn buscar_paginado(termo, livro_id, testamento, exata, escopo, paginacao)
    -> Result<ResultadoPagina>;                 // ORDER BY bm25(versiculos_fts); total
pub fn buscar(termo, livro_id, testamento, exata) -> Result<Vec<ResultadoBusca>>;
    // compat; agora ORDER BY bm25 e SEM truncamento silencioso (sem LIMIT 100)
pub fn buscar_anotacoes(termo, paginacao) -> Result<ResultadoPagina>;   // normalizar
pub fn buscar_favoritos(termo, paginacao) -> Result<ResultadoPagina>;   // normalizar
```

- **`ORDER BY bm25(versiculos_fts)`** (FTS5 `rank`); fallback `LIKE` mantém
  ordem canônica + mesma paginação + `total`. `total` = `COUNT(*)` sem paginação.
- **Sem `LIMIT 100` silencioso**: literal removido; `limite` configurável
  (padrão `LIMITE_BUSCA_PADRAO`, máx `LIMITE_BUSCA_MAXIMO`, `0`=tudo) +
  `total`/`total_paginas`. `pagina`+`limite` **ou** `offset` explícito.
- **Escopo** opcional incluindo `anotacoes`/`favoritos`
  (`Favoritos`→`v.id IN (favoritos)`; `Anotacoes`→`v.id IN (anotacoes)`;
  `Todos`→OR; `Versiculos`→nada). `buscar_anotacoes` casa `titulo`/`conteudo`/
  `texto`/`livro_nome`. `buscar_favoritos` casa `texto`/`nome`/`abreviação`.
- **`normalizar` consistente** (`crate::util::normalizar`: minúsculas sem
  diacríticos): `consulta_fts`; `buscar_like` agora `normalizar(v.texto) LIKE`;
  `buscar_anotacoes`/`buscar_favoritos`; **função SQL `normalizar(...)`**
  registrada (`create_scalar_function`, `SQLITE_DETERMINISTIC`); FTS5
  `unicode61 remove_diacritics 2`; UI `favoritos.rs`/`anotacoes.rs` passaram de
  `to_lowercase()` para `normalizar`.
- `LIMIT`/`OFFSET` são inteiros (`u32`) + `limite==0`→`LIMIT -1`; `MATCH`
  sempre parametrizado; filtros só interpolam `i64`/enum seguros.
- **Testes**: `busca_paginada_total_bm25_e_escopo`,
  `busca_favoritos_normaliza_acentos`, `busca_deus_e_acentos` (atualizado:
  sem `<=100`); `normalizacao` (util).

### #60 App/UI (src/app.rs, src/ui/busca.rs)

`busca_pagina`, `busca_limite` (`LIMITE_BUSCA_PADRAO`), `busca_total`,
`busca_total_paginas`, `busca_escopo`. `executar_busca` → `buscar_paginado`.
Métodos `busca_pagina_anterior`/`busca_pagina_proxima`/`set_busca_pagina`/
`set_busca_limite`/`set_busca_escopo`. UI: `total`, `página N de M`, botões
**Página anterior/Próxima página**, `ComboBox` escopo (Versículos/Favoritos/
Anotações/Tudo); `agendar` reseta página 1; `resultados.len()`→`total`.

### #61 Acessibilidade WCAG 2.2 (src/a11y.rs, src/theme.rs, src/app.rs, src/ui)

Novo módulo **`crate::a11y`**:

- **`widget_info`**: `pub fn widget_info(resp, tipo, rotulo, ativo)`,
  `botao`, `selecionavel` → `egui::WidgetInfo::{labeled,selected}` +
  `egui::WidgetType`. Rótulos acessíveis; `Response::widget_info`.
- **`announce` / live region** (WCAG 4.1.3): `pub fn announce(ctx,msg)`,
  `announce_com_nivel`, `app.announce`, `app.set_status` anuncia;
  AccessKit `Role::Status` + `Live::Polite` (`LIVE_REGION_ID`); overlay de
  status renderiza + `announce`. **Status auto-some não apaga o anúncio.**
- **Contraste WCAG AA testado**: `contrast_ratio`, `luminance` (sRGB→linear,
  WCAG); `CONTRASTE_AA_TEXTO=4.5`, `CONTRASTE_AA_GRANDE=3`, `CONTRASTE_AAA_TEXTO=7`;
  testes `theme::testes_contraste` (ink/ink_soft/gold/wine/moss sobre
  paper/surface ≥4.5; alto contraste ≥7; `ALVO_MINIMO`≥44). Paleta clara
  `gold` escurecida (`#8A6A2F`→`#7A5A28`, 4.49→5.65).
- **Alto contraste**: `Tema::AltoContraste` (`alto_contraste`), paleta
  branco/negro + azul-marinho/vermelho/verde escuros, bordas explícitas;
  config + botão + menu.
- **Escala global ≥200%**: `app.escala_global` (clamp 0.5–3.0),
  `ctx.set_zoom_factor`, `set_escala_global`/`aumentar`/`diminuir`/`resetar`
  + `set_escala_global(2.0)` "200%"; persistido `escala_global`. `TamanhoFonte`
  (14–20) e `Ctrl+=/-/0` texto preservados.
- **`reduce_motion`**: `app.reduce_motion`, `set_reduce_motion`, persistido
  `reduce_motion`, `theme::apply(..., reduce_motion)` → `style.animation_time=0`;
  config + menu. (WCAG 2.3.3/2.2.2.)
- **`ALVO_MINIMO` 24→44** (WCAG 2.5.5/2.5.8).
- **Teclado completo + documentado**: Tab/Shift-Tab, Enter/Espaço, setas,
  `F`/`N`, `Ctrl+*`, `Esc`; versículos **focáveis**; overlay **Atalhos**
  atualizado; config/menu; `docs`. **Fasear** resto.

### #64 Menu nativo `muda` (src/native_menu.rs, src/app.rs)

- **Fila limitada**: `MAX_FILA_MENU = 1024`; `try_push` (descarta novo **com
  log** `eprintln!`, não cresce indefinidamente); app drena no `update`.
- **Poisoning tratado e logado**: `travar_fila()` — `match lock`, em `Err`
  `eprintln!`, `PoisonError::into_inner`, `Mutex::clear_poison`; eventos
  **não** perdidos silenciosamente (antes `if let Ok` / `unwrap_or_default`).
- **`set_event_handler(None)` no shutdown/drop**: `shutdown()`
  (`muda::MenuEvent::set_event_handler(None)` + limpa fila, idempotente),
  `Drop for NativeMenu`, `Drop for BibliaApp`. (muda 0.22 suporta `None`.)

---

## Conflitos entre #60/#61/#64 + resolução

1. **`normalizar` vs FTS5 tokenizer.** #60 pede `normalizar` consistente;
   FTS5 já usa `unicode61 remove_diacritics 2`. Resolução: aplicar
   `crate::util::normalizar` na entrada (`consulta_fts`) + `LIKE normalizar()`
   + função SQL `normalizar` + mesma função no app/UI; **não** reimplementar
   tokenizer FTS. `unicode61` continua no schema.
2. **`ORDER BY bm25` vs `ORDER BY l.ordem`.** #60 pede relevância. `buscar`
   agora `bm25`. **Mas** fallback `LIKE`, `buscar_anotacoes`, `buscar_favoritos`
   mantêm ordem canônica `l.ordem,v.capitulo,v.numero` (sem ranking FTS).
   `total` independe da ordem. `buscar_por_referencia` mantém ordem canônica.
3. **`LIMIT 100` vs sem truncamento.** #60: removido. `buscar`→sem limite;
   `buscar_paginado`→`limite`+`total`. Const. `LIMITE_BUSCA_PADRAO`, não `100`.
4. **`Ctrl+=/-/0` (texto #21) vs escala global #61.** egui tem zoom built-in +
   app já usa `Ctrl+=/-/0` para `TamanhoFonte`. **Não** rebindei teclas;
   escala global adicionada separada (menu/config/métodos; ≥200%). Resolução:
   manter `TamanhoFonte` + `Ctrl` legado + `escala_global` independente.
   (Pendente: revisar conflito de teclas — ver lista P2.)
5. **`ALVO_MINIMO` 24 vs 44.** #61 exige ≥44 → bump. Contrato antigo dizia 24.
6. **`Tema` 3 variantes vs alto contraste.** aditivo `Tema::AltoContraste`;
   contrato `Claro/Escuro/Sistema` preservado.
7. **`reduce_motion`** não existe em egui 0.31 `Options`. Resolução app-level
   (`style.animation_time=0`).
8. **`announce`** não existe em egui 0.31. Resolução `crate::a11y::announce`
   sobre AccessKit `accesskit_node_builder` (`Role::Status`+`Live::Polite`).
9. **`set_event_handler(None)`.** muda 0.22 `Option<MenuEventHandler>`.
10. **`status` auto-some.** anuncia **antes** de limpar; não é perda silenciosa.

Se houver conflito externo, registrar **aqui** (`docs/proposta-60-61-64.md`).

---

## Resto (P2/P3 — "fasear", listado, não bloqueia P1)

**#60** paginar `buscar_anotacoes` dedup; `NEAR`/frase; scope matching de
conteúdo combinado; relevância no fallback LIKE; UI tamanho de página;
persistir página/escopo; `ORDER BY rank` configurável; índice `anotacoes` FTS.

**#61** checklist a11y no CI (`docs/acessibilidade.md` + job); `egui_kittest`;
revisão manual **Tab order/foco**; atalhos **customizáveis** (remap+persist);
`prefers-reduced-motion`/`prefers-contrast` do SO; `announce` Assertive erros;
`Role` mais ricos (heading/status/region); `labelled_by`; `ALVO_MINIMO`
por densidade; `rule` não-texto 3:1; escala persistida/fina + teclas dedicadas
(resolver conflito #4); localização pt-BR rótulos; teste screenshot contraste;
**Fase 2 WCAG** completa.

**#64** drop policy (FIFO/newest); `try_lock` no callback; métrica dropped;
reusar `muda::MenuEvent::receiver()`; `set_event_handler` chaining; testes de
poisoning/limite; logs `log` crate.

---

## Validação (NÃO rodar `cargo`, conforme tarefa)

- `rustfmt --edition 2021 --check` (sintaxe/formatação).
- Testes adicionados prontos para `cargo test` (**não executado**).
- CI sugerido (não nesta tarefa): `cargo fmt --check`,
  `cargo clippy --all-targets -- -D warnings`, `cargo test`,
  checklist a11y. **`cargo` não foi invocado.**
