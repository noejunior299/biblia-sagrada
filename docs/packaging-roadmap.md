# Roadmap de empacotamento — biblia-sagrada

> **Status: planejado (placeholder).** Nenhum artefato de AppImage, Flatpak,
> Windows ou macOS foi gerado nesta rodada. A release `1.3.0` continua
> publicando apenas `.deb` e `.rpm`, como nas versões `1.2.0` e `1.2.1`.
> Este documento registra o estado atual e o plano para a issue **#29**.

## Estado atual (1.3.0)

| Alvo | Formato | Situação |
| --- | --- | --- |
| Debian / Ubuntu | `.deb` (`cargo deb`) | Disponível desde 1.2.0 |
| Fedora / RHEL | `.rpm` (`cargo rpm build`) | Disponível desde 1.2.0 |
| Linux universal | AppImage | **Planejado** |
| Linux universal | Flatpak | **Planejado** |
| Windows | `.exe` / `.msi` (Squirrel/ZIP no legado) | **Planejado** |
| macOS | `.app` / `.dmg` | **Planejado** |

Os formatos existentes são configurados em `Cargo.toml`
(`[package.metadata.deb]` e `[package.metadata.rpm]`) e validados pelo CI em
`.github/workflows/ci.yml`. Os novos alvos entrarão no mesmo fluxo de artefatos,
mas **sem publicação automática**: a publicação na GitHub Release continua
manual, conforme `docs/release.md`.

## Plano por alvo

### AppImage (Linux)

- Ferramenta candidata: `linuxdeploy` + plugin `qt`/`gtk`, ou `appimage-builder`,
  executados em um runner Ubuntu com as libs de runtime já usadas pelo `.deb`.
- Entrada: binário `target/release/biblia-sagrada`, `assets/biblia-sagrada.desktop`,
  `assets/icon-256.png` e `assets/icon.svg`.
- Saída prevista: `biblia-sagrada-1.3.0-x86_64.AppImage`.
- Pendências: verificar `StartupWMClass`, `Exec` relativo (`$APPDIR`) e o
  ícone da janela (não pode regredir em relação ao `.deb`).

### Flatpak (Linux)

- Ferramenta candidata: `flatpak-builder` com runtime `org.freedesktop.Platform`
  e SDK correspondentes; manifest `io.github.noejunior299.BibliaSagrada.yml`.
- Entrada: fonte do crate + assets; dependências do sistema resolvidas pelo SDK
  (mesma lista de `libx11`, `libxkbcommon`, `wayland`, `alsa` e `gtk3` do RPM).
- Saída prevista: `.flatpak` / bundle único para instalação local.
- Pendências: escolher o ID de aplicativo e validar permissões (a app é
  offline e não precisa de rede; precisa apenas de `home` para o banco de dados).

### Windows

- Ferramenta candidata: `cargo build --release --target x86_64-pc-windows-msvc`
  seguido de WiX Toolset (`.msi`) ou `cargo-wix`; `.exe` standalone como
  artefato de fallback.
- Saída prevista: `biblia-sagrada-1.3.0-x86_64.exe` e
  `biblia-sagrada-1.3.0-x86_64.msi`.
- Pendências: empacotar `assets/icon.ico`, registrar o `.desktop` equivalente
  no menu Iniciar (atalho com ícone) e validar o SQLite embutido sem dependências
  externas.

### macOS

- Ferramenta candidata: `cargo build --release --target aarch64-apple-darwin`
  (e `x86_64-apple-darwin` via cross-compilação se disponível), `bundle` ou
  `cargo-bundle` para `.app`, e `hdiutil`/`create-dmg` para `.dmg`.
- Saída prevista: `BibliaSagrada.app` e `biblia-sagrada-1.3.0.dmg`.
- Pendências: ícone `.icns` derivado de `assets/icon-256.png`, assinatura/
  notarização (fora do escopo inicial) e validação do finder.

## Critérios de aceitação para a próxima rodada

1. Cada alvo produz um artefato com nome/versão previsíveis (1.3.0 ou superior).
2. `.desktop` e ícones válidos em todos os alvos Linux; equivalente de atalho e
   ícone em Windows/macOS.
3. CI gera e faz upload dos artefatos, sem action de publicação automática.
4. `docs/release.md` lista os novos formatos e o coordenador os anexa manualmente
   à Release por tag.
5. Nenhum artefato prometido neste roadmap é anunciado como existente antes de
   ser de fato gerado e validado.
