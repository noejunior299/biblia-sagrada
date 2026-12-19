# Roadmap de empacotamento — biblia-sagrada

> **Status atual:** app **1.4.13**; pacotes gerados por CI/scripts e
> publicados na GitHub Release por tag (job `release`, ver `docs/release.md`).

## Estado real por alvo

| Alvo | Formato | Situação | Como é gerado |
| --- | --- | --- | --- |
| Debian / Ubuntu | `.deb` | Disponível desde 1.2.0 | `cargo deb` (job `deb`) |
| Fedora / RHEL | `.rpm` binário + SRPM | Disponível desde 1.2.0 | `cargo rpm build` (job `rpm`) |
| Linux universal | `.AppImage` | **Implementado (1.4.0)** | `scripts/make-appimage.sh` (job `appimage`) |
| Linux universal | Flatpak | **Implementado (1.4.8)** | manifest em `packaging/` (job `flatpak`) |
| Windows | `.zip` com `.exe`, ícones e `.desktop` | **Implementado (1.4.0)** | job `windows` em `windows-latest` |
| macOS | `.app` (em ZIP) e `.dmg` | **Implementado (1.4.0)** | job `macos` em `macos-latest` |

Todos os jobs fazem upload com `actions/upload-artifact@v4`. Em push de
tag, o job `release` publica todos os artefatos na GitHub Release.

## Linux

### `.deb` e `.rpm`

São configurados em `Cargo.toml` (`[package.metadata.deb]` e
`[package.metadata.rpm]`), com spec em `.rpm/biblia-sagrada.spec`. O `.desktop`
e os ícones 48/128/256 px e SVG são sincronizados entre `assets/` e `.rpm/`.
O `.desktop` usa `Version=1.0` (versão da especificação Freedesktop.org) e
registra a versão do aplicativo em `X-AppVersion` (atual `1.4.13`, sincronizada com `Cargo.toml`).

### AppImage

`scripts/make-appimage.sh`:

1. `cargo build --release`.
2. Monta `target/appimage/AppDir` com `usr/bin/biblia-sagrada`, `.desktop` com
   `Exec=biblia-sagrada`, ícone 256 px em `usr/share/icons/hicolor`,
   `AppRun`, `.DirIcon` e as bibliotecas dinâmicas em `usr/lib` (DT_NEEDED
   via `ldd` + as carregadas via dlopen, como `libxkbcommon-x11`; exceto o
   núcleo do glibc e a pilha GL/Vulkan do host).
3. Baixa `appimagetool-x86_64.AppImage` da release **continuous** do
   AppImageKit e gera
   `target/appimage/Bíblia Sagrada-<versão>-x86_64.AppImage`
   (nome seguindo o `Name=` do desktop, como exige o catálogo AppImageHub).
4. Se o FUSE não estiver disponível, executa o appimagetool (e o smoke test)
   com `--appimage-extract-and-run`; o AppImage final continua sendo um
   AppImage comum e funcionará normalmente em sistemas com FUSE.

O job `appimage` valida o resultado com `SMOKE_TEST=1` sob Xvfb. Na máquina
onde o script foi executado localmente, `/dev/fuse` existe mas a biblioteca
`libfuse.so.2` não está disponível, então o caminho `--appimage-extract-and-run`
foi usado e o smoke test passou. A validação final foi feita com o caminho
padrão do script (`cargo build --release`, sem `BIBLIA_SKIP_BUILD`), depois que
os demais agentes concluíram a integração de `src/**`. Durante a integração,
o build chegou a falhar transitoriamente enquanto `src/ui/mod.rs` ainda não
declarava o módulo `historico`; não é uma limitação do empacotamento.

> **Limitação conhecida:** o AppImage empacota as bibliotecas dinâmicas
> (exceto núcleo do glibc e a pilha GL/Vulkan/driver, que vêm do host), mas
> o glibc máximo é o da base de build: por isso o job `appimage` do CI roda
> em container `ubuntu:22.04` (glibc 2.35) — buildar em sistema mais novo
> referencia `GLIBC_2.39` e o catálogo AppImageHub reprova no LTS mais
> antigo (#13769). O script recusa sair com glibc > 2.35 fora do diagnóstico
> (`BIBLIA_APPIMAGE_ALLOW_NEW_GLIBC=1`).

### Flatpak

Manifest em `packaging/io.github.noejunior299.BibliaSagrada.yml` (runtime
`org.freedesktop.Platform` 24.08). O job `flatpak` do CI compila o binário
(`cargo build --release --locked`), copia binário/`.desktop`/ícone para
`packaging/` e gera `biblia-sagrada-<versão>-x86_64.flatpak` com
`flatpak-builder` + Flathub; em tags, o bundle vai para a GitHub Release.
Para construir localmente, veja o cabeçalho do manifest.

## Windows

O job `windows` roda em `windows-latest`: `cargo build --release --locked` e
empacota, com `Compress-Archive`, o `biblia-sagrada.exe` junto de
`assets/icon.ico`, `assets/icon-256.png`, `assets/biblia-sagrada.desktop`,
`README.md` e `LICENSE` em:

```
biblia-sagrada-<versão>-x86_64-windows.zip
```

O `.desktop` é incluído como referência/documentação (o formato é
Freedesktop.org e não é usado pelo Windows). Um atalho real no menu Iniciar,
`.msi`/`.exe` instalador e assinatura de código **não** foram implementados.
O ZIP é publicado na GitHub Release pelo job `release` em push de tag (ver `docs/release.md`).

## macOS

O job `macos` roda em `macos-latest` e produz:

- `BibliaSagrada.app` (ZIP: `biblia-sagrada-<versão>-macos.app.zip`), com
  `Contents/MacOS/biblia-sagrada`, `Info.plist` com
  `CFBundleIdentifier=io.github.noejunior299.biblia-sagrada`, versão do app
  e ícone `biblia-sagrada.icns` gerado por `iconutil` a partir dos PNG em
  `assets/`;
- `biblia-sagrada-<versão>.dmg`, criado com `hdiutil create -format UDZO`.

É aplicada assinatura ad-hoc (`codesign --sign -`) apenas para que o bundle
seja válido no runner. **Não há assinatura de desenvolvedor nem notarização**;
o macOS Gatekeeper pode bloquear o `.dmg` baixado até que seja assinado e
notarizado ou aberto com a opção “Abrir mesmo assim”.

### Por que macOS exige um runner macOS

O build não pode ser feito no Linux: o SDK do macOS e as ferramentas Apple
(`iconutil`, `codesign`, `hdiutil`) só existem em macOS, e a distribuição do
SDK é restrita pela licença da Apple. Além disso, o eframe/egui usa backends
nativos (`objc2`, AppKit/CoreGraphics) que precisam ser compilados contra esse
SDK. Cross-compilação a partir do Linux não é suportada neste projeto; o job
`macos` é a única via para esse artefato.

## Critérios de aceitação

- [x] Artefatos com nome e versão previsíveis (1.4.0).
- [x] `.desktop` e ícones válidos nos alvos Linux; ícone e atalho equivalente
      no ZIP do Windows e no `.app` do macOS.
- [x] CI gera e faz upload dos artefatos; publicação automática em tags.
- [x] Flatpak implementado (1.4.8); `docs/release.md` atualizado.
- [ ] Instalador Windows (`.msi`) e assinatura/notarização macOS — pendentes.
