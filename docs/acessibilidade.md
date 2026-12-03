# Acessibilidade (WCAG 2.2) — checklist e teclado

Issue #61 (**faseado**). P1 em `docs/proposta-60-61-64.md`. App egui 0.31 +
AccessKit (`crate::a11y`).

## WCAG 2.2 — P1 entregue

- **1.4.1 Uso de cor**: informação não depende só de cor.
- **1.4.3 Contraste (AA)**: texto ≥4.5:1 (grande ≥3:1). `contrast_ratio`;
  testes `theme::testes_contraste`. Paletas clara/escura verificadas.
- **1.4.4 Reescalar texto**: escala global ≥200% (`escala_global`,
  `set_zoom_factor`); `TamanhoFonte`; `Ctrl+=/-/0`.
- **1.4.6 Contraste (AAA) / alto contraste**: `Tema::AltoContraste`.
- **1.4.11 Contraste não-texto (AA)**: bordas/controles (resto `rule`: ver P2).
- **2.1.1 Teclado**: operável por teclado (ver atalhos).
- **2.1.2 Sem armadilha de teclado**, **2.4.3 Ordem de foco**,
  **2.4.7 Foco visível** (`foco_visivel` + `widgets`): revisão P2.
- **2.4.11/2.4.13 Foco não obscurecido**, **2.5.5 Alvo (AAA)≥44**,
  **2.5.8 Alvo (AA)≥24**: `ALVO_MINIMO=44`.
- **2.3.3 Animação (interação)**: `reduce_motion` (`animation_time=0`).
- **4.1.2 Nome, Papel, Valor**: `widget_info`/AccessKit.
- **4.1.3 Status**: `announce`/live region (`Role::Status`+`Live::Polite`).

## Teclado (documentado; também em Ajuda → Atalhos)

| Tecla | Ação |
|---|---|
| Tab / Shift+Tab | próximo/anterior focável (controles, versículos, overlays) |
| Enter / Espaço | acionar controle focado / selecionar versículo |
| Ctrl+K | Buscar (foco no campo) |
| Ctrl+G | Ir para referência |
| Ctrl+, | Configurações |
| Ctrl+= / Ctrl+- | aumentar/reduzir texto |
| Ctrl+0 | restaurar tamanho do texto |
| Ctrl+Shift+T | alternar tema |
| ← / → | capítulo anterior/seguinte |
| ↑ / ↓ | versículo anterior/seguinte |
| F / N | favoritar / anotar versículo |
| F11 | tela cheia |
| Esc | fechar só o overlay do topo |

Escala global, reduce-motion e alto contraste: Configurações → Acessibilidade
e menu Visualizar.

## `announce`
`app.set_status`, `app.announce`, `crate::a11y::announce`. `widget_info`.
