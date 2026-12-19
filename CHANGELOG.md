# Changelog

Todas as mudanças relevantes deste projeto são documentadas aqui.
O formato segue [Keep a Changelog](https://keepachangelog.com/pt-BR/1.1.0/) e o
projeto adota [Versionamento Semântico](https://semver.org/lang/pt-BR/).

## [Unreleased]

## [1.4.13]

### Adicionado

- Update info embutida no AppImage (`gh-releases-zsync`) e `.zsync`
  publicado junto, para atualização com AppImageUpdate.
- `scripts/bump-version.sh`: sincroniza a versão de `Cargo.toml`,
  `Cargo.lock` e dos dois `.desktop` e valida com `check-version.sh`.

### Alterado

- `src/data/service.rs` dividido por domínio em `src/data/service/`
  (`busca`, `planos`, `exportacao`, `traducao`); sem mudança de API.
- i18n: as strings estáticas restantes de todas as telas e menus foram
  para `src/i18n.rs` (fundação da #184).

## [1.4.12]

### Corrigido

- AppImage reprovado no catálogo AppImageHub (#13769): build em
  `ubuntu:22.04` (glibc ≤ 2.35, roda no LTS mais antigo), bibliotecas
  empacotadas no AppDir (incl. `libxkbcommon-x11`, carregada via dlopen
  pelo winit) e nome do arquivo seguindo o `Name=` do desktop
  (`Bíblia Sagrada-<versão>-x86_64.AppImage`).

## [1.4.11]

### Corrigido

- Flatpak: acesso a Documentos/Imagens e portais de arquivo/abertura dentro
  do sandbox (#145).
- Leitor não varre mais favoritos linearmente por frame (índice `HashSet` +
  mapa de cores pré-computado) e a Início não clona coleções por frame
  (#148/#149).

### Adicionado

- Restaurar backup pela interface, com confirmação e backup prévio do estado
  atual (#146).
- Diálogos nativos para escolher onde exportar/importar (portal no Linux),
  com nome padrão datado (#147).
- Título da janela dinâmico com página e livro/capítulo atual (#151).
- Importar arrastando o arquivo de exportação para a janela (#152).
- Notificações agendadas de hora em hora (deduplicadas por dia) (#153).
- **Ouvir capítulo**: leitura em voz alta com a ferramenta de fala do sistema
  (espeak-ng/`say`/SAPI) (#154).
- **Tempo de leitura** por dia (schema v6) com cartão semanal na Início (#155).
- Card do versículo do dia também em story (1080×1920) e paisagem (1920×1080),
  salvo em Imagens (#145/#156).
- Atalhos de teclado documentados por completo no modal de ajuda (#157).

### Alterado

- Banco e backups com permissão restrita `0600` no Unix (#158).
- Importação recusa arquivos maiores que 100 MB antes de ler (#159).
- CI: Dependabot, `cargo deny` (licenças/bans) e job de screenshots por PR
  (#160/#162); MSRV declarada (`rust-version = "1.89"`).
- Flatpak atualizado para o runtime freedesktop 25.08 (#161).
- Estrutura: `.ics` e sessão em módulos próprios; chaves de configuração
  tipadas (#150).

## [1.4.10]

### Corrigido

- Card PNG auto-ajusta a fonte para versículos muito longos (#118).
- Planos com "repetir ao concluir" não reutilizam mais o progresso do ciclo
  anterior (#119).
- Export/import completo: capítulos lidos, pausa/repetição de planos e
  configurações restantes (movimento reduzido, escala, busca, atalhos) (#120).
- Importar dados pede confirmação e cria backup automático antes de
  substituir os dados atuais (#121).
- Flatpak: ícone e `StartupWMClass` do `.desktop` alinhados ao app-id (#122).
- Tamanho/posição da janela persistem entre execuções (#123).
- Intervalo do marcador por trecho é ajustado ao trocar de capítulo (#125).
- Brilho de hover no leitor vira contorno e não tinge mais o texto (#126).
- Agenda `.ics` segue o RFC 5545 (folding de linhas em 75 octetos) (#139).
- Fechar a janela com rascunho não salvo pede confirmação de descarte (#141).

### Adicionado

- CI: validação de tag × versão do `Cargo.toml` (#124), cancelamento de runs
  duplicadas do mesmo evento (#130) e auditoria de dependências com
  `cargo-audit` (#136).
- Aviso inline quando próximo/anterior usam a mesma tecla de atalho (#138).
- `rust-toolchain.toml` para builds reproduzíveis (#135).

### Alterado

- Telas leem do cache de dados (sem consultas SQLite por frame) e o leitor
  não clona mais a lista de versículos por frame (#127/#128).
- Dependências atualizadas — incluindo rusqlite 0.44, que corrige CVE no
  SQLite embarcado (#134/#136).
- Documentação de release, histórico e empacotamento atualizada (#132/#133).
- Limpeza de código morto; falhas de montagem do menu nativo agora são
  registradas em vez de silenciadas (#131/#137).
- Contraste WCAG também verificado no tema Vidro líquido, com composição de
  alfa sobre o fundo (#140).

## [1.4.9]

### Adicionado

- Tema **Vidro líquido**: superfícies translúcidas sobre base azul-tinta e
  cantos amplos (liquid glass).
- Leitor interativo: brilho dourado ao passar o mouse sobre o versículo,
  duplo clique abre a anotação e botão **Centralizar no versículo**.
- Início interativa: card do versículo do dia com Copiar/Favoritar/
  Compartilhar como imagem e CTA dourado em "Continuar leitura".

## [1.4.8]

### Adicionado

- Marcador por trecho no leitor: intervalo de versículos com cor e nota
  (schema v5, `marcadores_trecho`), presente no export JSON e no relatório
  TXT/PDF.
- Botão **Testar notificação** em Configurações e fallback `notify-send` no
  Linux quando o D-Bus falha.
- Pacote Flatpak (`io.github.noejunior299.BibliaSagrada`) construído pelo CI
  a partir de `packaging/io.github.noejunior299.BibliaSagrada.yml`.

## [1.4.7]

### Adicionado

- Editor visual de planos custom, exportação `.ics` e lembrete do plano do dia.
- Busca com frase/`NEAR`, persistência de escopo/tamanho e índice FTS de anotações.
- Acessibilidade: `egui_kittest`, checklist no CI, reduce-motion do SO e atalhos
  de leitura remapeáveis.
- Menu nativo com métrica de descartes e `try_lock`.
- CI publica a GitHub Release automaticamente em push de tag.

## [1.4.6]

### Adicionado

- Marcar capítulo como **lido** no fim da página da Bíblia, com estado
  persistido por capítulo (schema v3, `capitulos_lidos`).
- Sincronização nos dois sentidos com os planos de leitura: capítulo lido
  conclui os itens do plano e vice-versa.

## [1.4.5]

### Adicionado

- Sobre: criador **Noé Júnior Dombaxi Idagi**, foto de perfil, LinkedIn
  (`linkedin.com/in/noejunior299`), link do repositório e texto de código
  aberto (MIT), aberto a contribuições de qualquer pessoa.

### Corrigido

- `.deb` com dependências compatíveis com Ubuntu 24.04/Noble.

## [1.4.4]

### Adicionado / Corrigido

- Removido `TODO(#30)` obsoleto no Início; histórico completo já existe.
- Reconciliado `CHANGELOG.md` e `docs/packaging-roadmap.md` com versão/tag.
- Acessibilidade WCAG 4.1.3: `set_erro` / `announce_erro` anunciam erros como `Live::Assertive`.
- Acessibilidade WCAG 1.4.11: `CONTRASTE_AA_NAO_TEXTO=3.0`, contraste `rule` ajustado e teste não-texto.
- Busca #60 P2: UI expõe tamanho de página e botões **Página anterior / Próxima página**.

### #58 / #59 — Fase 1 (schema + API + testes); Fase 2 documentada

Ver `docs/proposta-58-59.md`. Integrado em PRs mergeadas. **`referencias_cruzadas` intocada.**

- **Schema `PRAGMA user_version` 1 → 2** (`VERSAO_SCHEMA`): migração
  `migrar_v1_para_v2` idempotente e testada.
  - #58: `favoritos.cor` (`TEXT`, `NULL` = favorito binário); `tags`;
    `favorito_tags`. `toggle_favorito` inalterado.
  - #59: `planos_leitura`, `plano_itens(plano_id,dia,livro_id,capitulo)`,
    `plano_progresso`.
- **#58 API**: `definir_cor_favorito`, `cor_favorito`, `favoritos_por_cor`,
  `tags`, `tags_favorito`, `adicionar_tag_favorito`, `remover_tag_favorito`,
  `favoritos_por_tag`, `favoritos_filtrados(CorFiltro, tag, OrdenarFavoritos)`;
  `Favorito` ganha `cor` + `tags`. Filtrar/ordenar por cor/tag.
- **#59 API**: `plano_hoje`, `marcar_concluido`, `progresso`, `planos`,
  `plano`, `plano_por_slug`, `plano_itens`, `plano_dia`, `iniciar_plano`,
  `reiniciar_plano`, `criar_plano`, `adicionar_plano_item`, `remover_plano_item`,
  `remover_plano`; `streak`, `%`, dias concluídos. Planos embutidos offline:
  `biblia-1-ano`, `nt-90-dias`, `salmos-proverbios`, `at-nt` + custom.
- **`VERSAO_EXPORTACAO` 1 → 2**: export inclui `cor`/`tags` (#58) e
  `planos_leitura` + `progresso` (#59); import retrocompatível com v1;
  `.ics` e Fase 2 (UI etc.) documentados, não implementados.

## [1.4.3]

### Corrigido — rolagem do versículo do dia

- O versículo do dia abre uma página limpa (`Versículo do dia`), com o texto
  em destaque, referência, ações de ler capítulo, copiar e favoritar.
- A rolagem automática até o versículo acontece **uma única vez** ao navegar
  (referência, busca, histórico). Depois disso o usuário rola livremente, sem
  ser puxado de volta a cada quadro.
- `Ir para referência` continua rolando até o versículo na página da Bíblia.


## [1.4.0] — 2026-12-01 (em integração, próxima release)

> Escopo do contrato `docs/final-seven-contract.md` (issues #28, #29, #30,
> #32, #38, #41 e #42). Nenhuma tag ou release foi criada por este agente.
> Itens marcados como **parcial** têm limitações documentadas abaixo.

### Interface, testes e dados

- CI do GitHub Actions em `push`/`pull_request` com `fmt`, `clippy`, `test`,
  `deb` e `rpm`, ampliada nesta rodada com `appimage`, `windows` e `macos`.
  Artefatos são apenas publicados como artefatos de CI (#28).
- Harness de UI sem dependência externa obrigatória, cobrindo Início, Bíblia,
  Busca, Configurações e Histórico (#28).
- Página de histórico completa: capítulos e versículos visitados, busca local,
  ordenação, remoção individual e “Limpar histórico” com confirmação (#30).
- “King James em Português (KJA)” exibida como tradução ativa e seletor das
  demais traduções desabilitado com explicação; aviso do versículo do dia ao
  abrir. **Parcial:** notificação nativa do SO segue pendente (#32).
- Menu egui com Arquivo, Editar, Visualizar, Navegação, Janela e Ajuda, todos
  com handlers e aceleradores de plataforma. **Parcial:** menu **nativo**
  (`muda`/serviços do macOS) não foi integrado — `eframe::CreationContext`
  expõe apenas `pub(crate) raw_window_handle`, e reescrever o event loop está
  fora do escopo (#38).
- Primeira execução não bloqueia a janela: importação em lote da KJA, FTS
  reconstruído uma vez, `wal_checkpoint(TRUNCATE)` ao final e overlay com
  progresso “Preparando a Bíblia… N/66” (#41).
- Tela cheia (`F11`), modo foco (`Esc`), impressão de capítulo em PDF e
  compartilhamento de versículo com referência + texto, com fallback para
  área de transferência. **Parcial:** diálogo de impressão e compartilhamento
  nativos do SO seguem pendentes (#42).

### Build, empacotamento e documentação

- Novo script `scripts/make-appimage.sh`: compila em release, monta o AppDir
  com `.desktop` e ícone 256 px, baixa o `appimagetool-x86_64.AppImage` e gera
  `biblia-sagrada-1.4.0-x86_64.AppImage`. Detecta a ausência de FUSE e usa
  `--appimage-extract-and-run` (#29).
- Jobs `appimage`, `windows` (ZIP com `.exe`, ícones e `.desktop`) e `macos`
  (`.app` com `Info.plist`/ícone e `.dmg` via `hdiutil`) no CI, sem publicação
  automática. macOS exige runner macOS; cross-compilação no Linux não é
  possível (#29).
- `docs/packaging-roadmap.md` e `docs/release.md` refletem os artefatos reais
  e a versão 1.4.0; `.desktop` (assets e RPM) mantém `Version=1.0` e passa a
  declarar `X-AppVersion=1.4.0` (#29).
- Flatpak, instalador Windows (`.msi`) e assinatura/notarização macOS seguem
  como pendências do roadmap (#29).

## [1.3.0] — 2026-11-30

> Escopo do contrato de integração `docs/all-issues-contract.md`
> (issues #18–#44). Release publicada pelo coordenador com `.deb`, `.rpm`
> binário e SRPM. Nenhuma tag ou release foi criada por este agente.

### Interface e leitura

- Conteúdo longo de todas as páginas passa a rolar com `ScrollArea` (#18).
- Falha ao abrir/criar o banco é exibida em overlay, sem tela em branco (#19).
- Tema “Sistema” acompanha a preferência do SO (#20).
- Atalhos alinhados à documentação: `Ctrl+=`/`Ctrl+-`/`Ctrl+0`,
  `Ctrl+Shift+T`, `Ctrl+K`, `Ctrl+G`, `F11` e `Esc` (#21, #42).
- Versículo do dia passa a cobrir todos os livros, por mapping determinístico
  por data (#22).
- Saudação usa o fuso horário real em vez da variável `TZ` (#33).
- Filtro de livros aceita acentos e navegação por teclado (#25).
- Botões e ações da leitura com foco visível e fonte ≥ 12 px (#26).
- Histórico de leitura completo em “Leitura recente” (#30).
- Sidebar recolhível, com preferência persistida (#37).
- Barra de menus nativa: Arquivo, Editar, Visualizar, Navegação, Janela e
  Ajuda (#38).
- Editor de anotação com foco inicial, confirmação ao descartar e `Esc`
  fechando apenas o overlay do topo; “Nova anotação” abre o editor (#39, #40).
- “Ir para referência” (`Ctrl+G`) e paginação da busca (#44).
- Tela cheia, modo foco, imprimir e compartilhar (#42).

### Dados e desempenho

- Importação/exportação com validação de schema e versão, preservando os dados
  do usuário (#23).
- Estatísticas de uso e versão do app/tradução na tela Sobre (#24).
- Consultas e coleções não são refeitas a cada repaint (#27).
- Registro de versículo no histórico deixa de duplicar entradas (#34).
- Importação da KJA em lote (uma transação, FTS reconstruído uma vez e
  `wal_checkpoint(TRUNCATE)` ao final), reduzindo o tempo de primeira carga
  (#41, #43).

### Build, CI e documentação

- GitHub Actions em push/PR: `cargo fmt --all -- --check`,
  `cargo clippy --all-targets -- -D warnings`, `cargo test --locked`,
  `cargo deb` e `cargo rpm build`, com upload de artefatos — sem publicação
  automática (#28).
- Roadmap documentado para AppImage, Flatpak, Windows e macOS em
  `docs/packaging-roadmap.md`; nenhum desses artefatos foi gerado nesta rodada
  (#29).
- Perfil release com `opt-level = "s"` mantendo LTO, `strip` e
  `codegen-units = 1`; Dockerfile passa a copiar `Cargo.toml`/`Cargo.lock`
  primeiro para cachear a camada de dependências (#35).
- `[lints.rust]`/`[lints.clippy]` no `Cargo.toml` (`unsafe_code = "forbid"`,
  `clippy::all = "warn"`) e criação deste `CHANGELOG.md` (#36).
- Versão do pacote bumpada para **1.3.0** em `Cargo.toml`, `Cargo.lock` e
  `.desktop`.

## [1.2.1] — 2026-11-30

### Corrigido

- Os pacotes `.deb` e `.rpm` passaram a instalar o arquivo
  `biblia-sagrada.desktop` e ícones em 48/128/256 px e SVG, de modo que o
  aplicativo aparece no menu do Ubuntu/GNOME e em desktops Freedesktop.org.
- Chaves de metadata RPM dos ícones corrigidas (`cargo rpm init` não as gera).

### Pacotes

- `biblia-sagrada_1.2.1-1_amd64.deb`
- `biblia-sagrada-1.2.1-1.x86_64.rpm`
- `biblia-sagrada-1.2.1-1.src.rpm`

## [1.2.0] — 2026-11-30

### Adicionado

- Migração do aplicativo para Rust com eframe/egui e SQLite embutido
  (`rusqlite` com `bundled`), substituindo a implementação Electron.
- Busca por referência direta: `Gênesis 5,2`, `Gn 5:2`, `Jo 3:16`, `Sl 23:1`,
  `Gênesis capítulo 5 versículo 2`.
- Histórico de versículos visitados, com acesso rápido na tela Início.
- Seletores e campos com cores coerentes nos temas claro e escuro.
- Novo ícone: livro aberto em velino com cruz dourada.
- Empacotamento com `cargo deb` e `cargo rpm`, substituindo o Electron Forge.

### Removido

- Toolchain Node.js/Electron e o diretório `.opencode/` do repositório (o skill
  de design permanece instalado apenas localmente).

### Pacotes

- `biblia-sagrada_1.2.0-1_amd64.deb`
- `biblia-sagrada-1.2.0-1.x86_64.rpm`
- `biblia-sagrada-1.2.0-1.src.rpm`

## [1.0.0] — 2025-08-17

### Adicionado

- Primeira versão oficial: leitura offline da Bíblia Sagrada King James
  Atualizada em português, com busca, favoritos e anotações.
- Pacote `biblia-sagrada_1.0.0_amd64.deb` publicado na GitHub Release cujo
  título é `# 📢 Version 1.1.0 - Release Notes`.

[1.4.0]: https://github.com/noejunior299/biblia-sagrada/compare/1.3.0...1.4.0
[1.3.0]: https://github.com/noejunior299/biblia-sagrada/compare/1.2.1...1.3.0
[1.2.1]: https://github.com/noejunior299/biblia-sagrada/compare/1.2.0...1.2.1
[1.2.0]: https://github.com/noejunior299/biblia-sagrada/compare/1.0.0...1.2.0
[1.0.0]: https://github.com/noejunior299/biblia-sagrada/releases/tag/1.0.0
