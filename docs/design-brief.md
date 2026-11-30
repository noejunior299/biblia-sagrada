# Design Brief — Bíblia Sagrada (migração para Rust + egui)

> "Lâmpada para os meus pés é tua palavra, e luz para o meu caminho." — Salmos 119:105

**Documento:** diagnóstico da interface atual e proposta visual para a versão Rust/egui.
**Escopo:** apenas design. Nenhum código-fonte foi alterado.
**Referências analisadas:** `assets/screenshot.png`, `src/index.css`, `tailwind.config.js`, `index.html`, `src/components/Layout.tsx`, `src/pages/{Inicio,Biblia,Busca,Favoritos,Configuracoes}.tsx`, `src/hooks/{useTema,useNavegacao}.tsx`, `assets/icon.svg`, `README.md`.
**Metodologia:** o skill `frontend-design` (anthropics/skills, Apache-2.0) foi aplicado em duas passagens: plano → revisão crítica → proposta final. A auto-crítica está registrada na §10.

---

## 1. Identidade visual atual

A interface é um app Electron/React com tema azul genérico de dashboard (Tailwind + shadcn/ui), enquanto o ícone da aplicação conta uma história diferente: couro marrom, páginas creme e cruz dourada. Há uma **cisão de identidade**: o ícone é reverente e artesanal; a janela é um SaaS azul.

| Superfície | Identidade percebida |
|---|---|
| Screenshot (tema escuro) | Sidebar cinza-azulada `#1F2937`, área de leitura quase preta `#0F172A`, acento azul `#3B82F6`, número de versículo em círculo azul, título centralizado. |
| `index.css` / `tailwind.config.js` | Tokens HSL padrão do shadcn/ui: primary azul, muted slate, radius 8px, sombras suaves. |
| `index.html` | `theme-color` azul, spinner azul, foco azul, font Inter pré-carregada. |
| `assets/icon.svg` | Fundo `#2C1810`, livro `#8B4513 → #A0522D`, páginas `#FFF8DC`, cruz `#FFD700 → #FFA500`, marcador `#DC143C`. |

**Atributo mais forte do produto:** a leitura da Escritura sem distração, offline e local. O visual deve servir ao texto — não competir com ele. A direção proposta parte do ícone (couro, velino, dourado) e descarta o azul de interface.

### Hierarquia atual (tela de leitura)

```
┌──────────────────────────────────────────────────────────┐
│ barra de título do Electron: "Bíblia Sagrada"            │
├──────────────┬───────────────────────────────────────────┤
│ sidebar 256  │ Mateus ▾            (dropdown cheio)      │
│ Início       │ ‹ Anterior   Capítulo [15] de 28  Próximo ›│
│ Bíblia ▸     ├───────────────────────────────────────────┤
│ Buscar       │              Mateus 15                    │
│ Favoritos    │              39 versículos                │
│ Anotações    │   ①  Então alguns fariseus e escribas...  │
│ Configurações│   ②  "Por que os seus discípulos..."      │
│              │   ③  Ponderou-lhes Jesus: ...             │
│ Bíblia King  │   ... ações só aparecem no hover ...      │
│ James / Versão em Português                              │
└──────────────┴───────────────────────────────────────────┘
```

Problemas estruturais visíveis: cabeçalho duplo (breadcrumb + título central), dropdown de livro com a mesma largura da janela, ações de versículo invisíveis até hover, numeração em círculos chamativos, e muito espaço vertical desperdiçado antes do texto.

---

## 2. Paleta atual (valores hex convertidos dos tokens HSL)

### Tema claro (`:root`)

| Token CSS | HSL | Hex | Uso |
|---|---|---|---|
| `--background` / `--card` | `0 0% 100%` | `#FFFFFF` | fundo e superfícies |
| `--foreground` | `222.2 84% 4.9%` | `#0F172A` | texto principal |
| `--primary` | `221.2 83.2% 53.3%` | `#3B82F6` | acento, seleção, foco |
| `--primary-foreground` | `210 40% 98%` | `#F8FAFC` | texto sobre acento |
| `--secondary` / `--muted` / `--accent` | `210 40% 96%` | `#F1F5F9` | superfícies secundárias |
| `--muted-foreground` | `215.4 16.3% 46.9%` | `#64748B` | texto auxiliar |
| `--border` / `--input` | `214.3 31.8% 91.4%` | `#E2E8F0` | filetes, inputs |
| `--destructive` | `0 84.2% 60.2%` | `#EF4444` | exclusão |
| highlight `mark` | yellow-200 | `#FEF08A` | termos buscados |

### Tema escuro (`.dark` / classes `dark:*`)

| Token | Hex aproximado | Uso |
|---|---|---|
| fundo (`--background`) | `#0F172A` (body usa `dark:bg-gray-900` = `#111827`) | área de leitura |
| sidebar (`dark:bg-gray-800`) | `#1F2937` | navegação |
| texto | `#F9FAFB` | leitura |
| primary | `#60A5FA` (azure) | acento |
| muted-foreground | `#94A3B8` | texto auxiliar |
| borda | `#334155` | filetes |
| highlight | `#854D0E` (yellow-800) | termos buscados |

Outros acentos avulsos: gradiente `#EFF6FF → #E0E7FF` (claro) / `#172554 → #312E81` (escuro) no "Versículo do Dia"; coração favorito `#EF4444`; ícone de Configurações `#3B82F6`; aviso de alterações não salvas `#FEF3C7` / `#78350F`.

---

## 3. Tipografia atual

- **Família:** `system-ui, -apple-system, Segoe UI, Roboto, ...` (`tailwind.config.js` e `index.html`). O `index.html` pré-carrega `/fonts/inter.woff2`, mas `public/` contém apenas `icon.png` e `icon.ico` → requisição 404; na prática a fonte nunca é a Inter.
- **Escala implícita:** `text-xs` 12, `text-sm` 14, `text-base` 16, `text-lg` 18, `text-xl` 20, `text-2xl` 24, `text-3xl` 30, `h-8 w-8` para ícones. Variáveis CSS declaradas (`--font-size-small` … `--font-size-extra-large`) existem, mas **não são usadas**.
- **Pesos:** `font-semibold`/`font-bold` em títulos e números; `italic` em citações bíblicas (`Inicio.tsx`, `Favoritos.tsx`).
- **Leitura:** `text-base leading-relaxed` (16px / ~26px) em `Biblia.tsx`; coluna `max-w-4xl` (896px) — cerca de 100+ caracteres por linha, longo demais para leitura confortável.
- **Configurações de fonte** (tamanho e família) existem na tela, mas não são aplicadas ao texto da Bíblia.
- **Personalidade:** nenhuma. A Escritura é exibida na mesma voz de um painel administrativo.

---

## 4. Problemas de UX encontrados

Prioridade **P0** (quebra a proposta de reverência/funcionalidade), **P1** (fricção importante), **P2** (polimento).

| # | Prioridade | Problema | Onde |
|---|---|---|---|
| 1 | P0 | **UI de depuração vazando para o produto:** estado de carregamento mostra "Livros carregados / electronAPI disponível / debugInfo", botões "Tentar Novamente" e "Testar API"; dezenas de `console.log` com emojis. Incompatível com um app devocional. | `Biblia.tsx:41-137, 208-265` |
| 2 | P0 | **Ações inalcançáveis:** botões de favorito/copiar/anotar/compartilhar usam `opacity-0 group-hover:opacity-100`. Invisíveis para teclado e toque. "Anotar" e "Compartilhar" da leitura, "Compartilhar" dos favoritos, "Anotar" da busca e "Ir para a Bíblia" não têm handler. | `Biblia.tsx:438-473`, `Favoritos.tsx:317-324,392-399`, `Busca.tsx:317-324` |
| 3 | P0 | **Personalização falsa:** "Sistema" é salvo mas nunca aplicado (`useTema` só aceita `claro|escuro`; `Configuracoes.tsx:118-120` só chama `setTema` quando não é sistema). Tamanho/família da fonte e "mostrar números dos versículos" são persistidos mas ignorados pela leitura. | `useTema.tsx:3-4`, `Configuracoes.tsx:97-131`, `Biblia.tsx:426` |
| 4 | P0 | **Sem feedback de ação:** copiar e favoritar apenas escrevem `console.log` ("Aqui você poderia mostrar uma notificação de sucesso"). | `Biblia.tsx:185-188`, `Busca.tsx:111-118`, `Favoritos.tsx:175-179` |
| 5 | P1 | **Estética de template:** primary azul `#3B82F6`, card de versículo do dia com gradiente azul→índigo, 4 cards idênticos de estatísticas, círculos azuis na numeração, sombra cinza padrão. Contradiz o ícone marrom/dourado e o pedido de sobriedade. | `Inicio.tsx:97-171`, `index.css`, `Biblia.tsx:426` |
| 6 | P1 | **Conteúdo de sistema no lugar de conteúdo devocional:** "Total de Versículos 31.102", "Livros Visitados", "Caracteres Médios" e "Bom dia!" fixo (independente do horário). Métricas ocupam mais espaço que o versículo do dia. | `Inicio.tsx:90,117-171`, `Favoritos.tsx:421-450` |
| 7 | P1 | **Itálico no texto bíblico** reduz legibilidade em blocos longos; deve ser reservado a notas do usuário. Citações com aspas duplas no versículo do dia. | `Inicio.tsx:106`, `Favoritos.tsx:359` |
| 8 | P1 | **Navegação de capítulo desajeitada:** dropdown "Mateus" ocupa toda a largura, seletor numérico centralizado entre "Anterior" e "Próximo", título repetido no topo e no rodapé; sem atalhos de teclado em um app desktop. | `Biblia.tsx:271-390, 481-507` |
| 9 | P1 | **Estados vazios e de erro genéricos:** buscas com menos de 3 caracteres só são explicadas depois que o usuário tenta; filtros escondidos; mensagens "Nenhum resultado encontrado" sem caminho de saída claro. | `Busca.tsx:42,254-269` |
| 10 | P1 | **Inconsistência de vocabulário:** menu "Buscar" × título "Buscar na Bíblia"; "Favoritos" × "Meus Favoritos" × "Favoritos Recentes"; "Anotações" × "Minhas Anotações". | `Layout.tsx:22-29`, páginas |
| 11 | P2 | **CSS duplicado e seletor inválido:** scrollbar definida em `index.html` (cinzas) e `index.css` (tokens); `.focus-visible:focus-visible` não é um seletor válido; `:focus` global desenha contorno azul também com mouse. | `index.html:95-145`, `index.css:60-92` |
| 12 | P2 | **Barra de rolagem nativa com setas** aparece na screenshot, quebrando a superfície contínua da leitura. | `assets/screenshot.png` |
| 13 | P2 | **Bloqueio de F5/Ctrl+R/F12/DevTools em produção** — postura hostil ao usuário em desktop. | `index.html:207-223` |
| 14 | P2 | **`dangerouslySetInnerHTML`** para destacar termos da busca; risco e acoplamento desnecessários. | `Busca.tsx:287-292` |

---

## 5. Princípios do redesign

1. **O texto é o herói.** A leitura ocupa o centro, com medida controlada e silêncio ao redor. Nenhum gradiente, nenhuma sombra decorativa na área de leitura.
2. **Reverência ≠ ornamento.** Dourado é um fio condutor, não um tema "religioso" saturado. Um único gesto expressivo por tela.
3. **Sobriedade material.** Couro, velino, tinta, filete. Hierarquia por espaçamento e regra fina, não por cards idênticos e sombras.
4. **Desktop de verdade.** Teclado primeiro, menus nativos, ações sempre visíveis e com feedback imediato.
5. **Nada de estado de depuração na experiência.** Detalhes técnicos ficam em `cfg!(debug_assertions)` ou na tela Sobre.
6. **Palavras que orientam.** Voz calmamente imperativa e sentença case: "Copiar versículo", "Salvo entre seus favoritos", "Nenhum favorito ainda. Toque no coração ao lado de um versículo para guardá-lo aqui."

---

## 6. Tokens propostos (concretos)

### Paleta — tema claro ("Velino")

| Nome | Hex | Papel |
|---|---|---|
| `paper` | `#F5F2EA` | fundo da janela; papel de leitura |
| `surface` | `#FBF9F4` | painéis, sidebar, campos |
| `ink` | `#1C1917` | texto principal (contraste ~14:1 sobre `paper`) |
| `ink-soft` | `#6B6256` | texto auxiliar, metadados |
| `rule` | `#D9D1C3` | filetes e divisores (1px) |
| `gold` | `#8A6A2F` | acento: seleção, foco, referência, número do versículo |
| `gold-wash` | `#EFE7D5` | preenchimento de seleção/pílula ativa |
| `wine` | `#8A3535` | favorito ativo |
| `moss` | `#3F6B4A` | confirmação |
| `amber` | `#9A6B1F` | atenção / alterações pendentes |

### Paleta — tema escuro ("Couro")

| Nome | Hex | Papel |
|---|---|---|
| `leather` | `#191310` | fundo da janela |
| `surface-dark` | `#241C18` | sidebar e painéis |
| `parchment` | `#F1EADF` | texto principal |
| `parchment-soft` | `#B3A697` | texto auxiliar |
| `rule-dark` | `#382C25` | filetes |
| `gold-light` | `#D4AF6A` | acento (contraste alto sobre `leather`) |
| `gold-wash-dark` | `#3A2F21` | seleção / ativo |
| `wine-light` | `#C96C6C` | favorito ativo |
| `moss-light` | `#7FAE8A` | confirmação |
| `amber-light` | `#D7A85C` | atenção |

**Derivação:** as cores vêm do próprio ícone — `#2C1810` → couro `#191310`, `#FFF8DC` → velino `#F5F2EA`, `#FFD700` → dourado dessaturado `#8A6A2F` / `#D4AF6A`, `#DC143C` → vinho `#8A3535`. Nada de azul `#3B82F6`, terracotta `#D97757` ou preto `#0B0B0B`.

### Tipografia e escala (px)

| Papel | Família | Tamanho | Peso | Altura da linha |
|---|---|---|---|---|
| Leitura bíblica | Literata (serif, embutida, OFL) | **18** (14–26 configurável) | 400 | 30 (1.67) |
| Versículo do dia | Literata | **22** | 400 | 34 |
| Título de capítulo | Literata | **26** | 500 | 32 |
| Título de página / UI | Source Sans 3 (OFL) | **20** | 600 | 28 |
| Corpo da interface | Source Sans 3 | **14** | 400 | 20 |
| Rótulos / metadados | Source Sans 3 | **12** | 500 | 16 |
| Número do versículo | Literata, algarismos antigos | **12** | 600 | — |

- **Medida de leitura:** 64–70 caracteres ≈ 620–680px de coluna; centralizada, sem justificação.
- **Espaçamento entre versículos:** 16px; entre parágrafos/capítulos: 32px; recuo da coluna: 24px (32px em janelas largas).
- **Tracking:** -0.01em em títulos, 0.01em em rótulos; **sem CAIXA ALTA** e sem itálico na Escritura.
- **Número do versículo:** algarismo simples em dourado, em calha fixa de 32px — sem círculo azul.

### Forma e movimento

| Token | Valor |
|---|---|
| Raio | 0px em painéis; 4px em botões e chips; 2px em campos |
| Borda | 1px `rule` / `rule-dark`; sem borda dupla |
| Elevação | nenhuma na leitura; sombra `0 2px 8px rgba(28,25,23,.08)` apenas em overlays |
| Transição | 120ms apenas em resposta a ação (abrir, confirmar); sem fade-in por seção |
| Respeito a movimento reduzido | nenhuma animação não solicitada; egui já é minimalista |

---

## 7. Mapa de telas

```
Início ──────► Leitura (capítulo) ──────► Busca ──────► resultado ──┐
   │                  │ ▲                                      │   │
   ├──► Leitura recente│ │ favorito / anotação                  └───┘
   ├──► Versículo do dia│                                             │
   └──► Favoritos / Anotações ◄──────────────────────────────────────┘
                                        Configurações (global)
Overlays: seletor de livro · editor de anotação · confirmação destrutiva · status
```

| # | Tela | Objetivo | Elementos (ordem de leitura) | Ação primária |
|---|---|---|---|---|
| 01 | **Início** | Retomar a leitura e encontrar o versículo do dia | Saudação situada pelo horário → Versículo do dia (sem gradiente, regra dourada à esquerda) → "Continue de onde parou" (1 card) → leitura recente (lista enxuta) → favoritos/anotações recentes | Continuar leitura |
| 02 | **Leitura** | Ler Mateus 15 sem distração | Barra de referência com ‹ capítulo › → título do capítulo + contagem → versículos com calha numérica → ações discretas sempre visíveis → navegação inferior enxuta | Avançar capítulo |
| 03 | **Busca** | Localizar versículos por palavra/frase | Campo grande no topo (Ctrl+K) → filtros em linha, não escondidos → contagem de resultados → lista de versículos com referência em dourado e termo sublinhado (sem `dangerouslySetInnerHTML`) | Abrir versículo |
| 04 | **Favoritos** | Reencontrar versículos guardados | Busca local + ordenação em linha → lista de versículos com referência, data e ações → estado vazio orientador | Abrir versículo |
| 05 | **Anotações** | Escrever e rever reflexões | Busca → lista por referência → editor lateral com data de alteração → estado vazio "Escreva sua primeira anotação" | Nova anotação |
| 06 | **Configurações** | Ajustar leitura e dados | Aparência (tema claro/escuro/sistema, aplicado na hora) → Leitura (tamanho 14–26, família, números, espaçamento) → Dados (exportar/importar, backup) → Sobre (versão, licença, SQLite) — sem botão "Salvar" | Ajustar diretamente |
| O1 | **Seletor de livro** | Escolher livro/capítulo rapidamente | Busca com foco automático → colunas Antigo/Novo Testamento → capítulos em grade | Selecionar livro |
| O2 | **Editor de anotação** | Anotar sem sair da leitura | Referência no cabeçalho → área de texto → "Salvar anotação" / "Cancelar" (Esc) | Salvar |
| O3 | **Status transitório** | Confirmar cópia/favorito | Linha discreta no topo, ~2,5s, sem modal; erro diz o que aconteceu e como corrigir | — |

### Wireframe — Leitura (tela principal)

```
┌─────────────────────────────────────────────────────────────┐
│ ‹   Mateus 15            [ 15 / 28 ]            ›    ⌕  ⚙  │  56px
├─────────────────────────────────────────────────────────────┤
│                                                             │
│                     Mateus 15                               │  26px serif
│                     39 versículos                           │  12px
│                                                             │
│   1   Então alguns fariseus e escribas, vindos de           │  18px/30
│       Jerusalém, foram até Jesus e questionaram:      ♡ ⧉ ✎ │
│                                                             │
│   2   "Por que os seus discípulos transgridem a             │
│       tradição dos anciãos? ..."                      ♡ ⧉ ✎ │
│                                                             │
├─────────────────────────────────────────────────────────────┤
│ ‹ Mateus 14                                   Mateus 16 ›   │  48px
└─────────────────────────────────────────────────────────────┘
   sidebar 220px (recolhível)  |  coluna 660px centralizada
```

Diferenças em relação à screenshot: cabeçalho único, sem círculos azuis, ações visíveis mas discretas, coluna mais estreita, sem scrollbar com setas, sem título duplicado.

---

## 8. Aplicação em egui (versão Rust)

| Conceito | Implementação egui sugerida |
|---|---|
| Estrutura da janela | `egui::SidePanel::left("nav").resizable(false).width(220.0)` (recolhível) + `TopBottomPanel::top("ref")` 56px + `CentralPanel` com `ScrollArea::vertical().id_source("capitulo").auto_shrink(false)`. |
| Tema e tokens | `struct Palette { paper, ink, gold, ... }` com `const` hex → `egui::Color32::from_hex`. `Visuals` customizados: `text_color`, `widgets.noninteractive.bg_fill`, `selection.bg_fill = gold-wash`, `widgets.hovered/focused.stroke = gold (1px)`. |
| Fontes | `egui::FontDefinitions` + `FontData::from_static(include_bytes!("..."))`: Literata para `TextStyle::Name("escritura")`/Heading, Source Sans 3 para `TextStyle::Body`/`Button`/`Small`. Ambas OFL, embutidas — sem dependência de fonte do sistema e sem 404. |
| Escala | Ajustar `style.text_styles` em um único `apply_design_system(ctx)`; tamanho de leitura configurável recria o `TextStyle` "escritura". |
| Versículo | `ui.horizontal()` com `RichText::new(numero).size(12).color(gold)` em `ui.add_space(32.0)` de calha; depois `ui.label(RichText::new(texto).size(18).family(Literata))`; `ui.add_space(16.0)` entre versículos. |
| Ações | Botões com `Button::image(...).frame(false)` sempre presentes, cor `ink-soft` em repouso e `gold`/`wine` em hover/foco. **Todo botão com handler real**; nenhuma ação morta. |
| Destaque de busca | Dividir o texto em segmentos e renderizar `RichText::underline()` — sem HTML. |
| Feedback | `Status` transitório no topo, removido por tempo (`Instant`) ou próxima ação; erros specifics. |
| Atalhos | `Ctrl+K` busca · `Ctrl+,` configurações · `←/→` capítulo · `↑/↓` versículo · `F` favorito · `N` anotação · `Esc` fecha overlay · `Ctrl+= / Ctrl+-` tamanho da fonte · `Ctrl+D` alterna tema. Registrados via `ctx.input_mut(|i| i.consume_key(...))`. |
| Menus nativos | `eframe::NativeOptions` + menus do sistema (Arquivo/Editar/Ver/Ajuda), conforme convenção desktop. |
| Persistência | Config em SQLite/serde, aplicada imediatamente no `ctx` (sem botão Salvar). Tema "Sistema" detectado uma vez e reativo. |
| Debug | Painel de estado apenas sob `cfg!(debug_assertions)`; release mostra apenas falha acionável: "Não foi possível abrir o banco de dados. Caminho: …". |
| Acessibilidade | Foco sempre visível (stroke dourado), contraste AA, alvos mínimos 24×24px, sem itálico no texto longo, sem movimento automático. |

---

## 9. Critérios de aceite

1. A leitura de um capítulo inteiro não exige clique em nenhuma ação oculta; todas as ações visíveis têm efeito observável.
2. Trocar tema, tamanho da fonte e exibição de números tem efeito imediato e persistente.
3. Nenhuma mensagem de depuração, `debugInfo` ou botão de teste aparece em release.
4. Texto bíblico em serif 18px/30, coluna 620–680px, sem itálico.
5. Cada estado vazio oferece uma próxima ação clara; cada erro diz o que aconteceu e como corrigir.
6. Navegação completa por teclado, com foco dourado visível.
7. Paleta do app coincide com a do ícone: nenhum azul `#3B82F6` em superfícies de produto.

---

## 10. Revisão contra o brief (auto-crítica do skill)

O skill `frontend-design` pede explicitamente que se identifiquem os "defaults" antes de construir. Foram descartados:

| Candidato "padrão de IA" | Decisão | Motivo |
|---|---|---|
| Cream `#F4F1EA` + serif alto contraste | **Revisado** → velino `#F5F2EA` | Mantido o papel, mas dessaturado e derivado de `#FFF8DC` do ícone, para não aquecer/texturizar a leitura. |
| Acento terracotta `#D97757` | **Rejeitado** → dourado antigo `#8A6A2F` / `#D4AF6A` | Vem da cruz `#FFD700` do ícone; mais sóbrio e coerente com a identidade existente. |
| Near-black `#0B0B0B` com acento ácido | **Rejeitado** → couro `#191310` | Fundo quente e material, ligado ao ícone; acento dourado, não fluorescente. |
| Kit de cards arredondados com sombra cinza | **Rejeitado** → filetes de 1px e ritmo vertical | Cards só onde a informação é realmente discreta (Início); leitura é contínua. |
| Broadsheet com regras e colunas densas | **Parcialmente** | Usa-se regra fina e coluna estreita, mas sem densidade jornalística; o texto bíblico pede respiro. |
| Eyebrows ALL-CAPS e marcadores 01/02/03 | **Rejeitado** | Nenhum conteúdo é uma sequência numerada; rótulos em sentença case. |
| "WORD — fragment" com travessão, pontos médios, "→" em botões | **Rejeitado** | Vocabulário simples e verbal, sem decorativo. |
| Hero com gradiente + número grande + stats | **Rejeitado** → versículo do dia em serif com uma única regra | As estatísticas de sistema foram removidas da posição de destaque. |
| Fade-in por seção / hover em cada card | **Rejeitado** | Apenas transição de 120ms em resposta a ação. |

**Gesto memorável único:** a coluna de Escritura em serif com o número dourado na calha e o versículo do dia marcado por uma única regra dourada. Todo o resto permanece quieto.

---

## 11. Ordem sugerida de implementação (fora do escopo deste documento)

1. `Palette` + `apply_design_system(ctx)` + fontes embutidas.
2. Shell egui (sidebar, barra de referência, central panel) e navegação com atalhos.
3. Tela de Leitura com actions reais e status transitório.
4. Configurações com aplicação imediata (tema, tipo, números).
5. Busca, Favoritos, Anotações e Início; por fim, exportação/importação e Sobre.

*Fim do design brief.*
