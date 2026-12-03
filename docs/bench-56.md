# Benchmark #56 — consultas SQLite e `.clone()` por frame

Evidência de **não regressão** após os caches por frame e a remoção de `.clone()`
por repaint. Mesma medição antes/depois (mesma máquina, `cargo test` dev).

## Metodologia

Harness temporário (`src/ui/testes.rs`, não commitado): redesenha a página
**Início** `n = 300` frames em um `egui::Context` real com `BibliaApp`
(banco em memória), após 5 frames de aquecimento; mede `Instant::now()` total e
por frame. Cada frame executa `ui::inicio::ui`.

- **Antes**: `cb1c9ca` (base, sem caches; `inicio.rs` consulta
  `historico*`, `favoritos`, `anotacoes`, `versiculo_dia` no SQLite **a cada
  frame** e clona).
- **Depois**: `agent/issue-56` (caches `app.*`, `versiculo_dia` cacheado 1×/dia,
  `estatisticas` cacheadas, sem `.clone()` por frame, sem `COUNT(*)` por frame).

## Resultado

| Versão | Total (300 frames) | Por frame | Consultas SQLite/frame (Início) |
|---|---|---|---|
| **Antes** (`cb1c9ca`) | 566.93 ms | **1.89 ms** | ~6+ (`historico`, `historico_versiculos`, `favoritos`, `anotacoes`, `versiculo_dia`(3), `COUNT(*)`…) |
| **Depois** (`agent/issue-56`) | 330.05 ms | **1.10 ms** | **0** (leitura de cache; invalidação só em mutação) |

**~1.7× mais rápido por frame; sem regressão.** Consultas SQLite e `COUNT(*)`
saem do caminho por frame; `versiculo_dia` é recalculado no máximo 1×/dia.

## Garantias de teste (não-bench)

- `versiculo_dia_cache`, `historico_cache_invalidado_em_mutacao`,
  `favoritos_e_estatisticas_cache_invalidado`, `anotacoes_cache_invalidado`,
  `configuracoes_cache_invalidado` (`src/ui/testes.rs`).
- `versiculo_dia`, `passo_importacao_idempotente`, etc. (`src/data/service.rs`).

Reproduzir: `cargo test` / `cargo clippy --all-targets -- -D warnings`.
