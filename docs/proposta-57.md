# Proposta #57 — Referências cruzadas

> Fallback documentado no pedido: se `src/data/service.rs` conflitar, a
> implementação segue esta proposta. Como `service.rs` **não** está em conflito,
> a fase 1 já foi implementada diretamente no serviço; este documento registra
> o desenho para revisão e para a fase 2 (UI).

## Objetivo

Referências cruzadas (versículos relacionados) por versículo, **offline**:
schema + seed empacotados, API no serviço canônico, painel por versículo e
navegação. **Não toca** `favoritos` nem `planos`.

## Fase 1 — schema + API + teste

### Migração nomeada `referencias_cruzadas`

Infraestrutura mínima de migração em `SqliteBibliaService::inicializar`:

```sql
CREATE TABLE IF NOT EXISTS schema_migrations (
    nome TEXT PRIMARY KEY,
    aplicada_em DATETIME DEFAULT CURRENT_TIMESTAMP
);
```

Migração `referencias_cruzadas` (idempotente, transacional, registrada em
`schema_migrations`), aplicada após o schema base (`SCHEMA_SQL`):

```sql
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
```

`PRAGMA foreign_keys=ON`; `versiculo_id`/`referencia_versiculo_id` referenciam
`versiculos(id)`. `PRAGMA user_version` permanece como está (não conflita).

### Seed offline

- Arquivo `assets/referencias-cruzadas.json`, emitido no binário via
  `include_str!` (`crate::data::seed::referencias_cruzadas()`).
- Derivado de *OpenBible Cross References* (**CC-BY 4.0**,
  <https://www.openbible.info/labs/cross-references/>), remapeado à
  versificação canônica **KJV/KJA** (66 livros; `livro_id` = ordem canônica +1;
  `Gn 1,1` = `(1,1,1)`).
- Linhas compactas:
  `[de_livro_id, de_capitulo, de_versiculo, para_livro_id, para_capitulo, para_versiculo, votos]`.
- Filtros: votos da comunidade ≥ 1; descarta auto-referências; intervalos
  (`A-B`) apontam ao **primeiro versículo** do intervalo; triplas sem versículo
  correspondente são ignoradas no `INSERT ... JOIN`.
- `semear_referencias_cruzadas()`: só semeia se `COUNT(referencias_cruzadas)=0`
  e `COUNT(versiculos)>0`; **nunca apaga** dados; `INSERT OR IGNORE`.
- Hooks: carga síncrona (`open`/`open_in_memory`), após `importar_kja`, no
  último passo de `passo_importacao` (importação diferida #41) e em bancos já
  populados. Roda após os versículos existirem.

### API

```rust
pub fn referencias_cruzadas(&self, versiculo_id: i64) -> Result<Vec<ReferenciaCruzada>>;
```

- Ordena por `votos DESC`, depois ordem canônica (`livros.ordem, capitulo, numero`).
- Alvo resolvido: `referencia_versiculo_id`, `livro_id`, `livro_nome`,
  `abreviacao`, `capitulo`, `versiculo_numero`, `texto`, `testamento`.
- Versículo inexistente / sem referências → `Vec::new()`.
- Navegação usa o `referencia_versiculo_id` com `versiculo()` (dados) /
  `BibliaApp::abrir_versiculo` (UI).

```rust
pub struct ReferenciaCruzada {
    pub id: i64,
    pub versiculo_id: i64,
    pub referencia_versiculo_id: i64,
    pub votos: i32,
    pub livro_id: i64,
    pub livro_nome: String,
    pub abreviacao: String,
    pub capitulo: i32,
    pub versiculo_numero: i32,
    pub texto: String,
    pub testamento: Testamento,
}
```

### Teste

`data::service::testes::referencias_cruzadas_migracao_seed_api_e_navegacao`:
migração aplicada + tabela; seed offline não-vazio; integridade referencial;
sem auto-referência; `Gn 1,1` (id 1) tem referências; ordenação `votos DESC`;
alvo resolve via `versiculo()` com `id/livro/capitulo/numero/texto` batendo;
versículo inexistente → vazio. Casos de seed em `data::seed::testes`.

## Fase 2 — UI (painel por versículo + navegar)

- `src/ui/referencias.rs`: `referencias::painel(ui, app, versiculo_id, palette)`.
- Botão por versículo "Referências" (não aparece em modo foco; não afeta
  favoritos); painel inline sob o versículo, com contagem, lista
  (`abrev cap,ver` + trecho) e "Fechar".
- Cada referência é clicável e tem "Abrir": **navega** via
  `BibliaApp::abrir_versiculo(referencia_versiculo_id)`.
- Estado em `BibliaApp`: `referencias_cruzadas`,
  `referencias_cruzadas_versiculo`; `toggle_referencias_cruzadas(versiculo_id)`.
- `ir_para(...)` (usado por `abrir_versiculo`) **fecha** o painel ao navegar.
- Reuso visual: `theme::palette`, `theme::botao_acao`, `theme::foco_visivel`,
  `util::referencia`, `util::truncar`, fonte `theme::ESCRITURA`, pt-BR.

## Restrições

- Branch `agent/issue-57`. **Não tocar** `favoritos` nem `planos`
  (nenhuma tabela/módulo/`service::favoritos*` alterada).
- Offline: sem rede em runtime; seed embutido.
