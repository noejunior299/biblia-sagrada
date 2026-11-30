# Toolchain Rust — app desktop (eframe/egui + rusqlite)

Ambiente preparado em **Ubuntu 24.04.5 LTS (noble)**, usuário `root`, worktree
atual `/root/.local/share/opencode/worktree/81988c/desktop-icon` (branch
`rust/all-issues`). Os caminhos `rust-migration`/`rust-polish` citados em seções
históricas abaixo são os worktrees originais da preparação; use o caminho atual
para os comandos da release `1.3.0`.

## Versões instaladas

| Componente | Versão |
| --- | --- |
| rustup | instalado via `https://sh.rustup.rs` (perfil `minimal`) |
| toolchain | `stable-x86_64-unknown-linux-gnu` (default) |
| rustc | `1.100.1 (20ddd0171 2026-11-25)` |
| cargo | `1.100.1 (3acc79c0c 2026-11-05)` |
| rustfmt | `1.11.0-stable` |
| clippy | `0.1.100` |
| eframe / egui (projeto) | `0.31.1` |
| rusqlite (projeto) | `0.32.1` com `features = ["bundled"]` |
| eframe (warm-up genérico) | `0.37.0` (features padrão + `glow`) |
| rusqlite (warm-up genérico) | `0.43.0` com `features = ["bundled"]` (`libsqlite3-sys 0.40.0`) |
| SQLite do sistema | `3.45.1` (`libsqlite3-dev`, pkg-config disponível) |
| Xvfb | `2:21.1.12-1ubuntu1.9` |
| ImageMagick | `8:6.9.12.98+dfsg1-5.2build2` (`import`, `identify`, `convert`) |

O `cargo add` resolveu as versões acima automaticamente para Rust 1.100.1.

### PATH

O instalador colocou os binários em `$HOME/.cargo/bin`. Para shells futuros:

```bash
# já criado: /etc/profile.d/rust.sh
export PATH="$HOME/.cargo/bin:$PATH"

# alternativa equivalente
source "$HOME/.cargo/env"
```

Verificação: `cargo --version && rustc --version && cargo fmt --version && cargo clippy --version`.

## Bibliotecas do sistema

Instaladas com `apt-get install -y`:

```
pkg-config libssl-dev libx11-dev libxkbcommon-dev libwayland-dev libxrandr-dev
libxi-dev libgl1-mesa-dev libudev-dev libasound2-dev libfontconfig1-dev
libcairo2-dev xvfb x11-apps imagemagick libsqlite3-dev
```

Runtime X11 necessário para o winit (carregado via `dlopen`, não puxado pelos `-dev`):

```
libxkbcommon-x11-0 libxcb-xinerama0 libxcb-cursor0 libxcb-icccm4 libxcb-image0
libxcb-keysyms1 libxcb-randr0 libxcb-render-util0 libxcb-shape0 libxcb-util1
libxcb-xkb1 libxcb-xfixes0 libgl1 libegl1 libgles2 libsm6 libice6
```

`mesa-vulkan-drivers` (lavapipe) e `libvulkan1` já estão presentes — o renderer
wgpu funciona em headless.

> Nota: sem `libxkbcommon-x11-0`, a app abre mas o winit panica com
> `Library libxkbcommon-x11.so could not be loaded`. Está instalado e validado.

## Build / run / test

O `Cargo.toml` do projeto já existe (binário `biblia-sagrada`, versão `1.3.0`):

```bash
source /etc/profile.d/rust.sh
cd /root/.local/share/opencode/worktree/81988c/desktop-icon

cargo build                       # debug
cargo build --release             # release (opt-level = "s", LTO, strip)
cargo run --bin biblia-sagrada    # debug (precisa de DISPLAY ou xvfb-run)
cargo run --release --bin biblia-sagrada
cargo test                        # testes unitários/de integração
cargo test --locked               # forma usada pelo CI
cargo test --release
cargo fmt --all -- --check        # checar formatação (forma usada pelo CI)
cargo fmt                         # formatar
cargo clippy --all-targets -- -D warnings
cargo deb                         # requer cargo-deb 3.8.0
cargo rpm build                   # requer cargo-rpm 0.8.0 + rpmbuild
```

Os mesmos comandos de validação rodam automaticamente no CI
(`.github/workflows/ci.yml`, issue #28). O perfil release foi ajustado na issue
#35 (`opt-level = "s"`, mantendo `lto`, `strip` e `codegen-units = 1`) e os
lints do crate foram explicitados na issue #36 (`unsafe_code = "forbid"` e
`clippy::all = "warn"`). `panic = "abort"` foi avaliado e não adotado para
preservar mensagens de erro e unwinding nos testes. A medição comparativa de
tamanho/tempo do binário (critério da issue #35) fica pendente do build final
feito pelo coordenador: meça `target/release/biblia-sagrada` e o tempo de
`cargo build --release` antes/depois da troca de `opt-level`.

Linha de base disponível (assets publicados da release `1.2.1`, via
`gh release view 1.2.1 --json assets`): `.deb` 5.799.524 bytes, `.rpm` binário
7.693.492 bytes e `.src.rpm` 7.714.944 bytes. O tamanho do binário descomprimido
(~17 MB, conforme a issue #35) e o tempo de build ainda precisam ser medidos no
build final da `1.3.0`.

## Rodar sob Xvfb e capturar screenshot

Forma recomendada (servidor virtual efêmero, display automático):

```bash
xvfb-run -a --server-args="-screen 0 1280x800x24" cargo run --release
```

Captura completa em um único comando (encerra a app depois do print):

```bash
xvfb-run -a --server-args="-screen 0 1280x800x24" bash -c '
  cargo run --release >/tmp/opencode/app.log 2>&1 &
  pid=$!
  sleep 5
  import -window root /tmp/opencode/app.png
  kill "$pid" 2>/dev/null
  wait "$pid" 2>/dev/null || true
'
identify /tmp/opencode/app.png
```

Servidor persistente (útil para iterar/abrir vários comandos):

```bash
Xvfb :99 -screen 0 1280x800x24 &
export DISPLAY=:99
cargo run --release &
sleep 5
import -window root /tmp/opencode/app.png
```

Capturar apenas a janela da app (útil para não pegar o desktop vazio):

```bash
xwininfo -root -tree | grep -i '<nome da app>'
import -window <window-id> /tmp/opencode/app-window.png
```

Alternativas ao `import` (ImageMagick): `xwd -root -silent | convert xwd:- /tmp/opencode/app.png`.
`scrot` e `gnome-screenshot` **não** estão instalados; `x11-apps` fornece
`xwininfo`, `xrandr`, `xwd`, etc.

Se o backend wgpu falhar em algum ambiente sem GPU, force o glow:

```rust
let mut options = eframe::NativeOptions::default();
options.renderer = eframe::Renderer::Glow; // requer feature "glow" no eframe
```

`LIBGL_ALWAYS_SOFTWARE=1` também ajuda em máquinas sem aceleração.

## Cache de warm-up (não apagar)

Projeto: `/tmp/opencode/rust-warmup/warmup`

```
[dependencies]
eframe = { version = "0.37.0", features = ["glow"] }
rusqlite = { version = "0.43.0", features = ["bundled"] }
```

Foram executados `cargo build` e `cargo build --release` (incluindo os backends
glow e wgpu e o SQLite embutido compilado do fonte). O `target/` resultante
(~4,2 GB) e o registry em `/root/.cargo` (~311 MB) devem ser reaproveitados
pela equipe de implementação — **não remover**.

Além disso, as versões **exatas do projeto** (`eframe/egui 0.31.1`,
`rusqlite 0.32.1` e demais dependências do `Cargo.toml`) já foram pré-compiladas
no próprio worktree, nos perfis debug e release (248 crates por perfil; `target/`
do worktree ~2,2 GB). Os logs estão em `/tmp/opencode/project-build-{debug,release}.log`.
No momento da preparação o código-fonte da equipe ainda apresentava 21 erros de
compilação (principalmente uso de APIs do egui 0.32+ como `FontFamily::Named`,
`TextStyle::Editing`, `Visuals::text_color()` e movimentação de `rgba` antes de
`width()`), então o binário final ainda não foi gerado — apenas as dependências
foram aquecidas. Nenhum arquivo de código-fonte do projeto foi alterado.

Validação feita: janela `rust-warmup` aberta sob `xvfb-run`, screenshot
`/tmp/opencode/app-warmup.png` (1280x800, 132 cores, texto renderizado); backend
wgpu default também testado (`/tmp/opencode/app-wgpu.png`, 127 cores). Logs de
build em `/tmp/opencode/rust-warmup/build*.log`.
