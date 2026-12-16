# Bíblia Sagrada — King James em Português

> "No princípio era o Verbo, e o Verbo estava com Deus, e o Verbo era Deus." — João 1:1

Aplicativo desktop **100% em Rust** para leitura offline da Bíblia Sagrada King James em Português. Busca, favoritos, anotações, histórico e temas, com dados guardados apenas no seu computador.

![Leitura da Bíblia](./docs/screenshots/biblia.png)

---

## Versão Rust

Esta versão substitui a implementação anterior em Electron/React/TypeScript por:

| Camada | Tecnologia |
|---|---|
| Interface | Rust + [eframe/egui](https://github.com/emilk/egui), fontes Literata e Source Sans 3 embutidas |
| Dados | SQLite via [rusqlite](https://github.com/rusqlite/rusqlite) (bundled), FTS5 para busca |
| Texto bíblico | `assets/KJA.json` incluído no binário (66 livros, 1.189 capítulos, 31.102 versículos) |
| Empacotamento | `cargo build --release`, `cargo deb`, `cargo install` |

Não há Node.js, Electron, navegador embutido, IPC nem serviços externos. As decisões de migração estão em [`docs/rust-migration-spec.md`](./docs/rust-migration-spec.md) e o contrato de código em [`docs/rust-api-contract.md`](./docs/rust-api-contract.md).

## Funcionalidades

- **Leitura** — 66 livros, capítulos e versículos; coluna de leitura em serif com numeração dourada opcional; rolagem em todas as telas; temas claro, escuro e sistema (com detecção do SO); tamanho e família de fonte configuráveis; tela cheia e modo foco.
- **Busca** — palavras e frases com FTS5, filtros por livro/testamento, busca exata, destaque dos termos, resposta com debounce de 500 ms (`Ctrl+K`). Também aceita referências como `Gênesis 5,2`, `Gn 5:2` ou `Gênesis capítulo 5 versículo 2`.
- **Favoritos** — marcar versículos durante a leitura ou busca, filtrar, ordenar, copiar e remover (`Ctrl+D`).
- **Anotações** — criar, editar e remover reflexões vinculadas a versículos; busca e ordenação locais.
- **Início** — versículo do dia, retomada da leitura, histórico de capítulos e de **versículos visitados diretamente** (por referência, busca, favoritos ou anotações), com acesso rápido a cada um.
- **Histórico** — tela própria com capítulos e versículos visitados, busca, ordenação, remover item individual e limpar tudo com confirmação.
- **Menu e atalhos** — barra de menus com Arquivo, Editar, Visualizar, Navegação e Ajuda; `Ctrl+K` busca, `Ctrl+G` ir para referência, `Ctrl+=/-/0` fonte, `Ctrl+Shift+T` tema, `F11` tela cheia, `←/→` capítulo, `F`/`N` favorito/anotação.
- **Dados** — exportação em JSON, TXT ou PDF, importação validada, backup automático do banco com rotação de 7 arquivos e aviso do versículo do dia ao abrir.
- **Configurações** — aparência, tipografia e dados aplicados imediatamente, sem botão "Salvar".
- **Atalhos** — `Ctrl+K` busca · `Ctrl+B` Bíblia · `Ctrl+D` favoritos · `Ctrl+Home` início · `←/→` capítulo · `Esc` fecha janelas.

## Telas

| Tela | Screenshot |
|---|---|
| Início | [`docs/screenshots/inicio.png`](./docs/screenshots/inicio.png) |
| Leitura | [`docs/screenshots/biblia.png`](./docs/screenshots/biblia.png) |
| Busca | [`docs/screenshots/busca.png`](./docs/screenshots/busca.png) |
| Favoritos | [`docs/screenshots/favoritos.png`](./docs/screenshots/favoritos.png) |
| Anotações | [`docs/screenshots/anotacoes.png`](./docs/screenshots/anotacoes.png) |
| Configurações | [`docs/screenshots/configuracoes.png`](./docs/screenshots/configuracoes.png) |
| Busca por referência | [`docs/screenshots/referencia.png`](./docs/screenshots/referencia.png) |
| Tema escuro | [`docs/screenshots/busca-escuro.png`](./docs/screenshots/busca-escuro.png) |

## Compilar do código-fonte (build reproduzível)

A toolchain é pinada em [`rust-toolchain.toml`](./rust-toolchain.toml): com
[rustup](https://rustup.rs) instalado, o `cargo`/`rustc`/`rustfmt`/`clippy`
usados são exatamente os do CI, em qualquer ambiente limpo.

### 1. Pré-requisitos do sistema

```bash
# Debian/Ubuntu (as mesmas libs do CI)
sudo apt-get update && sudo apt-get install -y --no-install-recommends \
  pkg-config libssl-dev libx11-dev libxkbcommon-dev libwayland-dev \
  libxrandr-dev libxi-dev libgl1-mesa-dev libudev-dev \
  libasound2-dev libfontconfig1-dev

# Fedora/RHEL: sudo dnf install pkgconf openssl-devel libX11-devel \
#   libxkbcommon-devel wayland-devel libXrandr-devel libXi-devel \
#   mesa-libGL-devel libudev-devel alsa-lib-devel fontconfig-devel
# Arch: sudo pacman -S base-devel pkgconf openssl libx11 libxkbcommon \
#   wayland libxrandr libxi mesa alsa-lib fontconfig
curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh
```

### 2. Build, verificação e testes

```bash
git clone https://github.com/noejunior299/biblia-sagrada.git
cd biblia-sagrada

cargo build --release --locked   # binário em target/release/biblia-sagrada
cargo fmt --all -- --check
cargo clippy --all-targets --locked -- -D warnings
cargo test --locked

./target/release/biblia-sagrada  # ou: cargo run --release --locked
```

`--locked` usa o `Cargo.lock` versionado: mesmas dependências, mesmo
binário. Empacotamento (`.deb`/`.rpm`, AppImage, Flatpak, APT) está na
seção seguinte e em [`docs/release.md`](./docs/release.md).

## Instalação e execução

```bash
git clone https://github.com/noejunior299/biblia-sagrada.git
cd biblia-sagrada

cargo build --release
cargo run --release

# Verificação
cargo fmt --all -- --check
cargo clippy --all-targets -- -D warnings
cargo test
```

O banco é criado em `~/.local/share/biblia-sagrada/biblia.db` (ou equivalente no seu sistema) na primeira execução. A importação de `KJA.json` acontece apenas uma vez; favoritos, anotações e histórico nunca são apagados por uma reimportação.

### Empacotamento

```bash
cargo install cargo-deb cargo-rpm
cargo deb          # gera .deb em target/debian/
cargo rpm build    # gera .rpm em target/release/rpmbuild/RPMS/x86_64/
```

AppImage: `scripts/make-appimage.sh`. Flatpak: manifest em
`packaging/io.github.noejunior299.BibliaSagrada.yml` (job `flatpak` do CI).
Windows (.zip) e macOS (.app/.dmg) são gerados pelo CI no GitHub Actions; veja [`docs/packaging-roadmap.md`](./docs/packaging-roadmap.md).

Repositório APT assinado no GitHub Pages (`sudo apt install biblia-sagrada`): [`docs/apt-repo.md`](./docs/apt-repo.md).

```bash
sudo install -d -m 0755 /usr/share/keyrings

sudo curl -fsSL https://noejunior299.github.io/biblia-sagrada/apt/biblia-sagrada.gpg \
  -o /usr/share/keyrings/biblia-sagrada.gpg

echo "deb [signed-by=/usr/share/keyrings/biblia-sagrada.gpg] https://noejunior299.github.io/biblia-sagrada/apt stable main" \
  | sudo tee /etc/apt/sources.list.d/biblia-sagrada.list

sudo apt update
sudo apt install biblia-sagrada
```

Atualizar: `sudo apt update && sudo apt upgrade`.

O passo a passo completo, incluindo a versão da release e os comandos de publicação, está em [`docs/release.md`](./docs/release.md).

### Capturas de tela

```bash
# Requer Xvfb e ImageMagick
scripts/capture-screenshots.sh target/release/biblia-sagrada docs/screenshots
```

As variáveis `BIBLIA_DEMO=1` e `BIBLIA_DEMO_PAGE=inicio|biblia|busca|favoritos|anotacoes|configuracoes` abrem uma tela específica com dados de exemplo; são usadas apenas pelo script de captura.

## Design

A identidade visual foi redesenhada a partir do ícone do aplicativo: velino `#F5F2EA`, couro `#191310` e dourado `#8A6A2F` / `#D4AF6A`, com o texto bíblico como único gesto expressivo. O ícone foi redesenhado como livro aberto com cruz dourada (`assets/icon.svg`, rasterizado para todos os tamanhos). O diagnóstico, os tokens e a auto-crítica estão em [`docs/design-brief.md`](./docs/design-brief.md). O skill `frontend-design` (Apache-2.0, origem: `anthropics/skills`) permanece instalado globalmente, mas não é versionado neste repositório.

## Estrutura

```
src/
├── main.rs              # janela e inicialização do eframe
├── app.rs               # estado, navegação, atalhos e ações
├── theme.rs             # paleta, fontes e estilo do egui
├── util.rs              # referências, datas e destaque de busca
├── data/
│   ├── models.rs        # tipos de domínio
│   ├── seed.rs          # leitura de KJA.json
│   ├── service.rs       # SQLite, FTS5 e operações de dados
│   └── mod.rs
└── ui/
    ├── sidebar.rs, inicio.rs, biblia.rs, busca.rs,
    ├── favoritos.rs, anotacoes.rs, configuracoes.rs,
    └── overlays.rs
assets/
├── KJA.json             # texto bíblico (4,4 MB)
├── referencias-cruzadas.json  # referências cruzadas offline (#57; CC-BY 4.0)
├── fonts/               # Literata e Source Sans 3 (OFL)
└── icon-*.png           # ícones do aplicativo
```

## Licença

MIT. Consulte [`LICENSE`](./LICENSE). As fontes embutidas são licenciadas sob SIL Open Font License (ver `assets/fonts/OFL-*.txt`).
As referências cruzadas em `assets/referencias-cruzadas.json` derivam de *OpenBible Cross References* (CC-BY 4.0, <https://www.openbible.info/labs/cross-references/>).

Soli Deo Gloria.
