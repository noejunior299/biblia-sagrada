# Proposta — issues #58 (favoritos cor/tags/marcadores) e #59 (planos de leitura)

> Documento de referência para **conflitos** entre os requisitos das issues,
> as restrições da tarefa e o estado atual do código. Se algo não bater,
> **este arquivo** (`docs/proposta-58-59.md`) prevalece para as decisões
> abaixo; o restante segue `docs/rust-api-contract.md` e
> `docs/rust-migration-spec.md`.

> **Status (atualizado):** documento histórico da rodada #58/#59. A **Fase 2**
> abaixo foi entregue nas rodadas seguintes (UI de planos/favoritos, `#90`–`#105`,
> marcadores por trecho `#108`, `.ics` `#95`); o texto original da proposta segue
> preservado para contexto das decisões.

Branch: `agent/issue-58`. Escopo entregue nesta rodada (**Fase 1**); a
**Fase 2** está documentada no fim e **não** foi implementada **nesta rodada**.

---

## 0. O que NÃO foi tocado

- **`referencias_cruzadas`** (`src/data/seed.rs`, migração/schema referente a
  referências cruzadas, issue #57): **nenhuma** alteração. A migração de
  schema desta entrega (`migrar_v1_para_v2`) só:
  - `ALTER TABLE favoritos ADD COLUMN cor TEXT;` (condicional), e
  - `CREATE TABLE IF NOT EXISTS` para tabelas **novas** (`tags`,
    `favorito_tags`, `planos_leitura`, `plano_itens`, `plano_progresso`).
  Nada é removido (`DROP`) nem renomeado; `referencias_cruzadas` permanece
  intacta. Idempotente.
- `toggle_favorito(versiculo_id) -> Result<bool>`: **assinatura e semântica
  inalteradas**. Favorito binário continua possível: `cor` é `NULL` e não há
  tags. Favoritar por `toggle_favorito` e só então definir cor/tag.

---

## 1. Faseamento

| | Fase 1 (entregue) | Fase 2 (documentada; entregue depois) |
|---|---|---|
| **#58** | migration `favoritos.cor` + `tags`/`favorito_tags`; API de cor/tag; filtro/ordenação; `toggle_favorito` compat; export/import `VERSAO_EXPORTACAO` bump + retrocompat; schema bump; testes | UI escolher cor; realce no texto; filtros/ordenação na UI; `marcadores` por trecho (`inicio`/`fim`); `.ics`? (n/a) |
| **#59** | migration `planos_leitura`, `plano_itens(dia,livro_id,capitulo)`, `plano_progresso`; planos embutidos offline + custom; `plano_hoje`, `marcar_concluido`, `progresso`, `reiniciar`; export/import; testes | Tela do plano (hoje, checklist, %, streak, reiniciar, atalho); `.ics` (separado); notificações; UI custom builder; repetição semanal |

A tarefa pede explicitamente: **MVP Fase 1 = schema + API + tests** e
**documentar Fase 2**. Nenhuma mudança de UI (`src/ui`, `src/app.rs`) nesta
entrega.

---

## 2. Versionamento

- **Schema SQLite**: `PRAGMA user_version` `1 → 2` (`VERSAO_SCHEMA = 2`).
  Migração `migrar_v1_para_v2`, idempotente, **testada**
  (`migracao_v1_para_v2_testada`). Bancos v1 ganham tudo sem perda; dado
  existente preservado. `history-api.md` dizia `user_version` permanece em 1 —
  superado por esta issue.
- **Exportação JSON**: `VERSAO_EXPORTACAO` `1 → 2`. `exportar` emite
  `schema_versao`/`schema_version` = 2. **Retrocompat**: `importar` aceita
  versão **1** (sem `cor`/`tags`, sem `planos_leitura`) e versão 2; rejeita
  `0` e `> 2`. Chaves novas são opcionais na importação.

---

## 3. Issue #58 — favoritos `cor` / `tags` / `marcadores`

### Decisão de schema

Escolhida a opção `favoritos.cor` + `tags`/`favorito_tags` (a outra opção da
issue, `marcadores(versiculo_id,cor,inicio,fim,nota)`, fica como **Fase 2**:
marcador por trecho; ver §5). 

```sql
-- favoritos ganha coluna opcional (migration v2):
ALTER TABLE favoritos ADD COLUMN cor TEXT;          -- NULL = sem cor (favorito binário)

CREATE TABLE IF NOT EXISTS tags (
    id INTEGER PRIMARY KEY,
    nome TEXT NOT NULL UNIQUE COLLATE NOCASE,        -- trim; case-insensitive
    criado_em DATETIME DEFAULT CURRENT_TIMESTAMP
);
CREATE TABLE IF NOT EXISTS favorito_tags (
    favorito_id INTEGER NOT NULL REFERENCES favoritos(id) ON DELETE CASCADE,
    tag_id      INTEGER NOT NULL REFERENCES tags(id)      ON DELETE CASCADE,
    PRIMARY KEY (favorito_id, tag_id)
);
CREATE INDEX IF NOT EXISTS idx_favorito_tags_tag ON favorito_tags(tag_id);
```

`cor` é **texto livre** (`NULL` = sem cor). Paleta **recomendada** para a UI
(Fase 2; não é `CHECK` no banco):

`amarelo`, `verde`, `azul`, `rosa`, `roxo`, `laranja`, `vermelho`, `cinza`.

### API (`SqliteBibliaService`, `src/data/service.rs`; modelos em `models.rs`)

```rust
// compat (inalterado)
pub fn toggle_favorito(&self, versiculo_id: i64) -> Result<bool>;
pub fn is_favorito(&self, versiculo_id: i64) -> Result<bool>;
pub fn favoritos(&self) -> Result<Vec<Favorito>>;        // agora com cor + tags

// novo — cor (#58)
pub fn definir_cor_favorito(&self, versiculo_id: i64, cor: Option<&str>) -> Result<()>;
pub fn cor_favorito(&self, versiculo_id: i64) -> Result<Option<String>>;
pub fn favoritos_por_cor(&self, cor: Option<&str>) -> Result<Vec<Favorito>>; // None = só sem cor

// novo — tags (#58)
pub fn tags(&self) -> Result<Vec<String>>;
pub fn tags_favorito(&self, versiculo_id: i64) -> Result<Vec<String>>;
pub fn adicionar_tag_favorito(&self, versiculo_id: i64, tag: &str) -> Result<()>;
pub fn remover_tag_favorito(&self, versiculo_id: i64, tag: &str) -> Result<()>;
pub fn favoritos_por_tag(&self, tag: &str) -> Result<Vec<Favorito>>;         // case-insensitive

// novo — filtrar + ordenar (#58)
pub fn favoritos_filtrados(&self, cor: CorFiltro, tag: Option<&str>, ordem: OrdenarFavoritos)
    -> Result<Vec<Favorito>>;
```

Modelos:

```rust
pub struct Favorito { /* ...campos atuais..., pub cor: Option<String>, pub tags: Vec<String> */ }
pub enum CorFiltro { Qualquer, SemCor, Cor(String) }            // default Qualquer
pub enum OrdenarFavoritos { Recente, Antigo, Cor, Tag, Referencia } // default Recente
```

Ordenação `Cor`: coloridos primeiro (alfabético), sem cor por último, depois
referência. `Tag`: por primeira tag (sem tag por último), depois referência.
`adicionar_tag_favorito` falha se o versículo não é favorito; `remover_*` é
no-op. `definir_cor_favorito(None)`/vazio = sem cor; sem efeito se não é
favorito. Remover um favorito (`toggle_favorito` off) remove seus vínculos
(`ON DELETE CASCADE`); tags órfãs permanecem no catálogo `tags`.

### Export/import (#58)

`favoritos[]` ganha `cor` (`string|null`) e `tags` (`string[]`).
`VERSAO_EXPORTACAO` 1→2. v1 sem essas chaves importa como sem cor/sem tag.

---

## 4. Issue #59 — `planos_leitura`

### Schema

```sql
CREATE TABLE IF NOT EXISTS planos_leitura (
    id INTEGER PRIMARY KEY,
    slug TEXT UNIQUE,                                  -- estável p/ embutidos; NULL p/ custom
    nome TEXT NOT NULL,
    descricao TEXT,
    embutido INTEGER NOT NULL DEFAULT 0,               -- 1 = embutido offline
    total_dias INTEGER NOT NULL DEFAULT 0,             -- MAX(dia)
    inicio TEXT,                                        -- 'YYYY-MM-DD'; NULL = não iniciado (dia 1 hoje)
    criado_em DATETIME DEFAULT CURRENT_TIMESTAMP
);
CREATE TABLE IF NOT EXISTS plano_itens (
    id INTEGER PRIMARY KEY,
    plano_id INTEGER NOT NULL REFERENCES planos_leitura(id) ON DELETE CASCADE,
    dia INTEGER NOT NULL,                              -- 1-based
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
    concluido_em DATETIME DEFAULT CURRENT_TIMESTAMP,   -- 'YYYY-MM-DD HH:MM:SS' local
    PRIMARY KEY (plano_id, dia, livro_id, capitulo)
);
CREATE INDEX IF NOT EXISTS idx_plano_progresso_plano ON plano_progresso(plano_id);
```

### API

```rust
// nomes exigidos pela issue:
pub fn plano_hoje(&self, plano_id: i64) -> Result<Option<PlanoDia>>;
pub fn marcar_concluido(&self, plano_id: i64, dia: i32, livro_id: i64, capitulo: i32,
                        concluido: bool) -> Result<()>;
pub fn progresso(&self, plano_id: i64) -> Result<Progresso>;

// leitura:
pub fn planos(&self) -> Result<Vec<PlanoLeitura>>;
pub fn plano(&self, plano_id: i64) -> Result<Option<PlanoLeitura>>;
pub fn plano_por_slug(&self, slug: &str) -> Result<Option<PlanoLeitura>>;
pub fn plano_itens(&self, plano_id: i64, dia: Option<i32>) -> Result<Vec<PlanoItem>>;
pub fn plano_dia(&self, plano_id: i64, dia: i32) -> Result<Option<PlanoDia>>;

// controle:
pub fn iniciar_plano(&self, plano_id: i64) -> Result<()>;      // inicio = hoje
pub fn reiniciar_plano(&self, plano_id: i64) -> Result<()>;    // `reiniciar`: limpa progresso + inicio=hoje

// planos custom:
pub fn criar_plano(&self, nome: &str, descricao: Option<&str>) -> Result<i64>;
pub fn adicionar_plano_item(&self, plano_id: i64, dia: i32, livro_id: i64, capitulo: i32) -> Result<()>;
pub fn remover_plano_item(&self, plano_id: i64, dia: i32, livro_id: i64, capitulo: i32) -> Result<()>;
pub fn remover_plano(&self, plano_id: i64) -> Result<()>;      // só custom; embutidos não removíveis
```

Modelos `PlanoLeitura`, `PlanoItem` (com `concluido`), `PlanoDia`, `Progresso`.

**`plano_hoje` / dia atual.** `dia = clamp((hoje - inicio).dias + 1, 1, total_dias)`;
sem `inicio` ou data inválida => `1`; `total_dias == 0` => `1`. `plano_hoje`
não muta. `PlanoDia.itens` traz `concluido`. `marcar_concluido` valida que o
item `(plano,dia,livro,capitulo)` existe; `concluido=false` remove.
`concluido_em` é timestamp **local**.

**`progresso`.** `total_itens`, `itens_concluidos`, `restante`,
`percentual` (`0..=100`, `0` se vazio), `dias_concluidos` (dias com todos os
itens concluídos), `dia_atual`, `total_dias`, **`streak`**: dias consecutivos
no calendário local com ao menos uma conclusão, terminando hoje ou ontem
(via `substr(concluido_em,1,10)`).

### Planos embutidos offline (#59)

Semeados idempotentemente (`slug` único + `INSERT OR IGNORE`, `embutido=1`,
nunca apaga; no-op sem `livros`), em **ordem canônica** (`livros.ordem`,
capítulo). Capítulos vêm de `capitulos`. Distribuição uniforme determinística
`dia = (indice * dias) / total + 1`. **Totais bíblicos**: Bíblia 1189 cap.,
AT 929, NT 260, Salmos 150 + Provérbios 31 = 181.

1. **`biblia-1-ano`** — "Bíblia em 1 ano": 1189 capítulos em **365** dias.
2. **`nt-90-dias`** — "Novo Testamento em 90 dias": 260 NT em **90** dias.
3. **`salmos-proverbios`** — "Salmos e Provérbios": 181 em **30** dias.
4. **`at-nt`** — "Antigo e Novo Testamento (paralelo)": **365** dias; cada dia
   recebe capítulos do AT **e** do NT (duas listas distribuídas sobre 365 e
   combinadas; 1189 itens no total; NT conclui antes do fim).  ← *interpretação
   de "AT/NT"*

> **Ambiguidade resolvida:** a issue nomeia "Salmos+Provérbios" e "AT/NT" sem
> duração. Escolhas: Salmos+Provérbios = 30 dias; "AT/NT" = AT∥NT em paralelo
> em 365 dias. Documentado aqui; ajustável na Fase 2.

### Export/import (#59)

`planos_leitura` no JSON (`VERSAO_EXPORTACAO` 2): cada plano com `itens`
(`dia,livro_id,capitulo`) e `progresso`. Importação **só** toca planos se a
chave `planos_leitura` estiver presente (retrocompat v1); re-semeia embutidos.
`ON DELETE CASCADE`. 

### `.ics` — separado (issue: "Separado `.ics`. Fasear.")

**Não** faz parte da Fase 1. Fase 2 exporta `.ics` (RFC 5545) com um `VEVENT`
por dia de `plano_itens`, sem tocar este schema/API.

---

## 5. Fase 2 — o que fica documentado e NÃO implementado

### #58 Fase 2
- **UI**: escolher cor; paleta; filtrar/ordenar por cor/tag na tela Favoritos;
  **realce no texto** (highlight); atalhos. (Camada `src/ui`.)
- **Marcadores por trecho**: tabela alternativa
  `marcadores(versiculo_id, cor, inicio, fim, nota)`; `inicio/fim` offsets de
  caractere; `nota`. Coexiste ou substitui `favorito_tags` conforme decisão de
  produto. Schema aditivo; `VERSAO_SCHEMA` → 3.
- **Tags em anotações** (issue menciona `anotacoes` separada sem tags).
- Export TXT/PDF incluir cor/tag (hoje só JSON).

### #59 Fase 2
- **Tela do plano**: hoje, checklist por dia, marcar concluído, %, streak,
  reiniciar, "iniciar"; **atalho**; página/rota; integração Início.
- **`.ics`** export (separado).
- **Notificações/lembretes**; **repetição semanal**; **pausa/retomar**;
  **editor visual de planos custom**; **reorder de dias**; **mesclar** planos.
- **Streak por dia do plano** vs calendário (hoje: calendário local).
- **`.ics`/iCal** + **sincronização**.

---

## 6. Conflitos e resoluções

| Conflito | Resolução |
|---|---|
| Issue pede UI + `marcadores(...trecho)`; tarefa pede **MVP Fase 1 schema+API+tests** | Fase 1 só schema+API+tests; UI/`marcadores` em Fase 2 (§5). |
| `referencias_cruzadas` vs migração nova | Não tocar `referencias_cruzadas`; migração aditiva independente. |
| `toggle_favorito` vs favorito com cor | `toggle_favorito` inalterado; cor/tag via API separada; binário = `cor NULL`. |
| `VERSAO_EXPORTACAO` bump vs retrocompat | 1→2; importar aceita v1; chaves novas opcionais. |
| `PRAGMA user_version` vs issue "schema bump" | 1→2 `VERSAO_SCHEMA`; migração testada. |
| `history-api.md` "user_version permanece 1" | Superado por esta issue. |
| `plano_itens(dia,livro_id,capitulo)` sem `plano_id` | `plano_id` adicionado (FK; `UNIQUE(plano_id,dia,livro_id,capitulo)`). |
| `plano_progresso` sem campos | `concluido_em` + chave `(plano_id,dia,livro_id,capitulo)`. |
| "AT/NT" e "Salmos+Provérbios" sem duração | §4 interpretação. |
| `schema_versao` inválido testava `2` | com bump, teste usa `3`. |

---

## 7. Verificação

```
cargo fmt --all -- --check
cargo clippy --all-targets -- -D warnings
cargo test
```

Testes novos (`src/data/service.rs` `mod testes`): compat `toggle_favorito`;
cor set/clear/filtro/ordenação; tags add/filter/remove/ordenação; **migração
v1→v2 testada**; export/import v2 cor+tags; **retrocompat v1**; planos
embutidos (4) + estrutura; `plano_hoje`; `marcar_concluido`; `progresso`
(%, dias, restante); `streak`; `reiniciar`; `dia_atual`; custom add/remove;
embutidos não removíveis; export/import planos.
