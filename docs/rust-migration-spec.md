# Especificação de Migração Rust — Bíblia Sagrada

> Documento de referência da migração Electron/React/TypeScript → Rust (eframe/egui + rusqlite).
> Analisado a partir de 62 arquivos versionados em `2ffe94a`.

## 1. Funcionalidades a preservar

- **6 telas**: Início, Bíblia (leitura), Buscar, Favoritos, Anotações, Configurações.
- **Navegação**: livro/capítulo/versículo, histórico de leitura, persistência entre sessões.
- **Leitura**: 66 livros, 1.189 capítulos, 31.102 versículos (KJA), temas claro/escuro/sistema, tamanho e família de fonte aplicáveis, numeração opcional dos versículos.
- **Busca**: termo com ≥3 caracteres, debounce 500 ms, filtros por livro/testamento e busca exata, até 100 resultados, destaque do termo.
- **Favoritos**: marcar/desmarcar, ordenar, filtrar, buscar localmente, copiar, remover.
- **Anotações**: criar/editar/remover por versículo, busca e ordenação, editor modal.
- **Versículo do dia**, estatísticas de uso, exportação de dados.
- **Atalhos e ações antes órfãs** (tema, fonte, favoritos, anotação, exportação) devem ter implementação real.

## 2. Schema SQLite canônico

```sql
CREATE TABLE livros (id INTEGER PRIMARY KEY, nome TEXT NOT NULL, abreviacao TEXT NOT NULL,
  testamento TEXT NOT NULL CHECK(testamento IN ('Antigo','Novo')), ordem INTEGER NOT NULL,
  capitulos_total INTEGER NOT NULL);
CREATE TABLE capitulos (id INTEGER PRIMARY KEY, livro_id INTEGER NOT NULL, numero INTEGER NOT NULL,
  versiculos_total INTEGER NOT NULL, UNIQUE(livro_id, numero));
CREATE TABLE versiculos (id INTEGER PRIMARY KEY, livro_id INTEGER NOT NULL, capitulo INTEGER NOT NULL,
  numero INTEGER NOT NULL, texto TEXT NOT NULL, UNIQUE(livro_id, capitulo, numero));
CREATE TABLE favoritos (id INTEGER PRIMARY KEY, versiculo_id INTEGER NOT NULL UNIQUE,
  criado_em DATETIME DEFAULT CURRENT_TIMESTAMP);
CREATE TABLE anotacoes (id INTEGER PRIMARY KEY, versiculo_id INTEGER NOT NULL, titulo TEXT NOT NULL,
  conteudo TEXT NOT NULL, criado_em DATETIME DEFAULT CURRENT_TIMESTAMP,
  atualizado_em DATETIME DEFAULT CURRENT_TIMESTAMP);
CREATE TABLE historico_leitura (id INTEGER PRIMARY KEY, livro_id INTEGER NOT NULL,
  capitulo INTEGER NOT NULL, acessado_em DATETIME DEFAULT CURRENT_TIMESTAMP);
CREATE TABLE configuracoes (chave TEXT PRIMARY KEY, valor TEXT NOT NULL);
CREATE VIRTUAL TABLE versiculos_fts USING fts5(livro_nome, capitulo, numero, texto,
  content='versiculos', content_rowid='id', tokenize='unicode61 remove_diacritics 2');
```

PRAGMAs: `journal_mode=WAL`, `synchronous=NORMAL`, `busy_timeout=30000`, `foreign_keys=ON`.
Índices em `versiculos(livro_id,capitulo)`, `favoritos(versiculo_id)`, `anotacoes(versiculo_id)`, `historico_leitura(livro_id)`.

## 3. Decisões de migração (correções das divergências do legado)

1. **FTS5 externo com triggers** (`content='versiculos'`) + `INSERT INTO versiculos_fts(versiculos_fts) VALUES('rebuild')`. O legado usava tabela contentless com INSERT inválido; busca estava quebrada.
2. **Um serviço canônico** (`SqliteBibliaService`), descartando `HybridBibliaService`, `BibliaService` legado e `JSONBibliaService` (IDs sintéticos corrompidos).
3. **Import só se `COUNT(versiculos)=0`** — nunca apagar favoritos/anotações/histórico do usuário. `PRAGMA user_version` para schema.
4. **Tema único** `Claro|Escuro|Sistema`, resolvido no egui (o legado tinha `claro|escuro` no hook e `sistema` na config, sem aplicação).
5. **Configurações aplicadas de verdade**: tamanho/família da fonte, números dos versículos; sem botão "Salvar", persistência imediata.
6. **Nenhuma ação morta**: copiar, anotar, favoritar, exportar, atalhos e menus têm handlers reais. Sem `debugInfo` em release.
7. **Histórico com dedupe e poda a 50**; UI mostra os 20 mais recentes.
8. **Versículo do dia determinístico**: `diaDoAno % total` (um único algoritmo).
9. **Fonte canônica dos livros é `assets/KJA.json`** (abreviações `Êx`, `1Tn`, nomes `Cânticos`, `Lamentações de Jeremias`).
10. **Destaque de busca com `RichText`**, sem HTML/`dangerouslySetInnerHTML`.
11. **Dados embutidos no binário** via `include_str!("../assets/KJA.json")`.
12. **Empacotamento**: cargo-deb/cargo-rpm substituindo Electron Forge; nome `biblia-sagrada`, versão `1.0.0`, MIT.

## 4. Contrato de código

Ver `docs/rust-api-contract.md` (modelos, trait de serviço, módulos e convenções).

## 5. Ordem de implementação

1. Cargo.toml + janela egui + tema/tokens + fontes embutidas.
2. Camada de dados (schema, seed KJA, FTS, serviço canônico) + testes.
3. Leitura (Bíblia) com seletor de livro, capítulos, ações e atalhos.
4. Busca, Favoritos, Anotações, Início.
5. Configurações, exportação, Sobre.
6. Build, screenshots sob Xvfb, README, PR.

## 6. Origens

`src/pages/*.tsx`, `src/components/*.tsx`, `src/hooks/*.tsx`, `src/database/*.ts`, `src/main.ts`, `src/preload.ts`,
`src/index.css`, `tailwind.config.js`, `index.html`, `README.md`, `assets/KJA.json`, `assets/icon.svg`.
O inventário detalhado por arquivo:linhas está no relatório do agent de exploração (resumo acima).
