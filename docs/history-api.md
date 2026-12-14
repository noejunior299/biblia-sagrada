# API de histórico de versículos e busca por referência

Implementada em `src/data/service.rs` (`SqliteBibliaService`) e `src/data/models.rs`.

## Modelo

```rust
pub struct HistoricoVersiculo {
    pub id: i64,
    pub versiculo_id: i64,
    pub acessado_em: String,
    pub livro_nome: String,
    pub abreviacao: String,
    pub capitulo: i32,
    pub numero: i32,
    pub texto: String,
}
```

## Métodos novos

```rust
pub fn registrar_versiculo(&self, versiculo_id: i64) -> Result<()>;
pub fn historico_versiculos(&self) -> Result<Vec<HistoricoVersiculo>>;
pub fn buscar_por_referencia(&self, termo: &str) -> Result<Vec<ResultadoBusca>>;
```

- `registrar_versiculo`: dedupe por `versiculo_id` (apaga a linha antiga antes de inserir) e poda para 50 linhas (`acessado_em DESC, id DESC`). Transação única. Uma segunda chamada **consecutiva** com o mesmo id é ignorada (sem nova linha e sem reescrita de `acessado_em`); se outro versículo foi registrado no meio, o reacesso volta ao topo.
- `historico_versiculos`: 20 acessos mais recentes, com join em `versiculos` e `livros`.
- `buscar_por_referencia`: até 10 resultados, ordem canônica (`l.ordem, v.capitulo, v.numero`). Não exige FTS5 e não lança erro para termo inválido — devolve `Vec::new()`.

Manutenção do histórico na página dedicada (#30):

```rust
pub fn remover_historico(&self, id: i64) -> Result<()>;
pub fn remover_historico_versiculo(&self, id: i64) -> Result<()>;
pub fn limpar_historico(&self) -> Result<()>;
```

Cada método usa uma transação única. `limpar_historico` apaga apenas
`historico_leitura` e `historico_versiculos`: favoritos e anotações intactos.

## Formatos aceitos pelo parser

Case-insensitive, sem acento, com ou sem pontuação e espaços extras. Exemplos:

- `Gn 5,2`, `Gn 5:2`, `Gn 5 2`, `gn 5, versículo 2`
- `Gênesis 5,2`, `Genesis 5:2`, `Gênesis capítulo 5 versículo 2`, `Gênesis 5 vers 2`, `Gênesis cap. 5 v. 2`
- **Capítulo sem versículo**: `Gn 1`, `Gênesis capítulo 1`, `Genesis cap 1` — devolve os 10 primeiros versículos do capítulo.
- `Sl 23:1`, `Jo 3:16`, `Mateus 15,3`, `Apocalipse 1:1`

Palavras ignoradas: `capítulo`, `cap`, `caps`, `versículo`, `vers`, `ver`, `v`, `versos`, `verso`.

Resolução do livro: abreviação exata (maior prioridade) → nome completo do KJA → aliases (`genesis`, `genese`, `exodo`, `salmos`, `provverbios`/`proverbios`, `mateus`, `joao`, `apocalipse`, entre outros). Exige capítulo válido (e, se informado, versículo válido) **e** existente no banco; caso contrário, lista vazia. O desempato `Jo`/`Jó` continua valendo sem versículo.

## Integração sugerida no app

- `abrir_versiculo(versiculo_id)` → chamar `db.registrar_versiculo(versiculo_id)`.
- `executar_busca()` → tentar `db.buscar_por_referencia(&termo)`; se não estiver vazio, usar esses resultados; senão cair para `db.buscar(...)` normal.
- Página de histórico → `db.historico_versiculos()` (campos prontos para exibição).

## Schema/migração

`CREATE TABLE IF NOT EXISTS historico_versiculos` e o índice `idx_historico_versiculos_versiculo` foram adicionados ao `SCHEMA_SQL`. Bancos existentes ganham a tabela sem perda de dados. (Nota atual: o schema evoluiu depois — `PRAGMA user_version` está em **5** (`VERSAO_SCHEMA`, migrações aditivas v1→v5 em `src/data/service.rs`); esta frase refletia apenas o estado da issue original.)
