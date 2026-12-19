# Guia de release — biblia-sagrada

> **Status:** runbook permanente do processo atual: bump de versão →
> PR/merge → tag anotada → o job `release` do CI publica a GitHub Release
> com todos os pacotes. Nada é publicado manualmente. A versão é sempre a
> de `[package].version` no `Cargo.toml` (fonte única: `scripts/version.sh`).

## 1. Estado atual verificado

- Tags no remoto seguem o padrão sem prefixo `v` (`1.4.9`, `1.4.10`, …),
  igual ao campo `version` do `Cargo.toml`. O job `version` do CI falha se a
  tag divergir da versão do `Cargo.toml` (#124).
- Toda release é publicada pelo CI em push de tag (job `release`): `.deb`,
  `.rpm` + SRPM, AppImage, ZIP Windows, `.app`/`.dmg` macOS e `.flatpak`.
- Bump de versão: `scripts/bump-version.sh <versão>` atualiza `Cargo.toml`,
  `Cargo.lock` e o `X-AppVersion` dos **dois** `.desktop` (`assets/` e
  `.rpm/`) de uma vez e roda `scripts/check-version.sh` no fim (#133); depois
  atualizar `CHANGELOG.md` e `docs/packaging-roadmap.md`.
- Empacotamento Linux: `[package.metadata.deb]` e `[package.metadata.rpm]` no
  `Cargo.toml`, `.rpm/biblia-sagrada.spec` com `@@VERSION@@`/`@@RELEASE@@`,
  entradas `.desktop` e ícones em 48/128/256 px + SVG.
- Repositório APT assinado em `apt/` (GitHub Pages), atualizado a cada
  release com `scripts/build-apt-repo.sh` — ver `docs/apt-repo.md`.

> Atenção: `cargo rpm --help` e `-h` retornam exit 1 nesta versão do cargo-rpm
> (quirk do abscissa). Use `cargo rpm help` / `cargo rpm help build` /
> `cargo rpm version`.

## 2. Pré-requisitos

```sh
export PATH="$HOME/.cargo/bin:$PATH"
cd <raiz-do-repositorio>

cargo deb --version   # cargo-deb 3.8.0
cargo rpm version     # cargo-rpm 0.8.0
rpmbuild --version    # RPM version 4.18.2 (via apt-get install -y rpm)
curl --version        # necessário para baixar o appimagetool
```

- Árvore de trabalho limpa e todas as alterações commitadas (`git status`,
  `git log -1`).
- CI verde em `.github/workflows/ci.yml`: `version`, `audit`, `fmt`, `clippy`,
  `test`, `deb`, `rpm`, `appimage`, `windows`, `macos` e `flatpak`.
- A entrada `.desktop` mantém `Version=1.0` (especificação Freedesktop.org) e
  declara a versão do app em `X-AppVersion=<versão>` (sincronizado com o
  `Cargo.toml`; `scripts/check-version.sh` reprova divergência).
- Runtime declarado pelo `.deb`: `libx11-6`, `libxkbcommon0`,
  `libwayland-client0`, `libasound2`, `libgtk-3-0`. Equivalentes no Fedora/RHEL
  para o `.rpm`: `libX11`, `libxkbcommon`, `libwayland`, `alsa-lib`, `gtk3`.

## 3. CI e artefatos

O workflow roda em todo `push` e `pull_request` e faz upload com
`actions/upload-artifact@v4`:

| Job | Runner | Comando | Artefato |
| --- | --- | --- | --- |
| `fmt` | ubuntu | `cargo fmt --all -- --check` | — |
| `clippy` | ubuntu | `cargo clippy --all-targets -- -D warnings` | — |
| `test` | ubuntu | `xvfb-run -a cargo test --locked` | — |
| `deb` | ubuntu | `cargo deb` | `biblia-sagrada-deb` |
| `rpm` | ubuntu | `cargo rpm build` | `biblia-sagrada-rpm` |
| `appimage` | ubuntu | `scripts/make-appimage.sh` | `biblia-sagrada-appimage` |
| `windows` | windows-latest | `cargo build --release --locked` + ZIP | `biblia-sagrada-windows` |
| `macos` | macos-latest | `cargo build --release --locked` + `.app`/`.dmg` | `biblia-sagrada-macos` |
| `flatpak` | ubuntu | `flatpak-builder` (manifest em `packaging/`) | `biblia-sagrada-flatpak` |
| `audit` | ubuntu | `cargo audit` | — |
| `release` | ubuntu | publica os artefatos na GitHub Release (**só em tags**) | — |

A publicação é automática: em push de tag, o job `release` anexa todos os
pacotes à GitHub Release (ver §6). macOS exige runner macOS (não é possível
cross-compilar no Linux: SDK/ferramentas Apple e licença).

## 4. Configuração de empacotamento

`cargo rpm build` exige `.rpm/biblia-sagrada.spec` **e**
`[package.metadata.rpm]` no `Cargo.toml`; ambos já estão presentes. Não rode
`cargo rpm init`: ele apende metadata ao `Cargo.toml` e sobrescreve ajustes
feitos à mão.

O spec usa `@@VERSION@@`/`@@RELEASE@@` e declara `Requires` e os arquivos:

```spec
Requires: libX11, libxkbcommon, libwayland, alsa-lib, gtk3

%files
%defattr(-,root,root,-)
%{_bindir}/*
%{_datadir}/applications/biblia-sagrada.desktop
%{_datadir}/icons/hicolor/48x48/apps/biblia-sagrada.png
%{_datadir}/icons/hicolor/128x128/apps/biblia-sagrada.png
%{_datadir}/icons/hicolor/256x256/apps/biblia-sagrada.png
%{_datadir}/icons/hicolor/scalable/apps/biblia-sagrada.svg
```

As chaves de `[package.metadata.rpm.files.<chave>]` são nomes reais de arquivos
dentro de `.rpm/`; se uma chave não existir, o `cargo-rpm` falha com erro de
I/O. Os arquivos de ícone e o `.desktop` estão sincronizados com `assets/`.

## 5. Build dos pacotes

```sh
# Debian (.deb) — o cargo-deb já compila em modo release
cargo deb
# saída: target/debian/biblia-sagrada_<versão>-1_amd64.deb

# RPM (.rpm) — o cargo-rpm já compila em modo release
cargo rpm build
# saída: target/release/rpmbuild/RPMS/x86_64/biblia-sagrada-<versão>-1.x86_64.rpm
# fonte: target/release/rpmbuild/SRPMS/biblia-sagrada-<versão>-1.src.rpm

# AppImage (Linux universal; compila em release e baixa o appimagetool).
# O nome segue o Name= do desktop e o job appimage do CI builda em
# ubuntu:22.04 (glibc 2.35) com as bibliotecas empacotadas — AppImageHub #13769.
scripts/make-appimage.sh
# saída: "target/appimage/Bíblia Sagrada-<versão>-x86_64.AppImage"
#        + o "….AppImage.zsync" (update info embutida; AppImageUpdate)
# O .zsync é publicado na mesma release que o AppImage.
# SMOKE_TEST=1 scripts/make-appimage.sh  # valida inicialização sob Xvfb

# Windows e macOS: gerados nos jobs windows/macos do GitHub Actions.
# Para reproduzir localmente, use um runner do mesmo sistema operacional.
```

Conferências rápidas antes de publicar:

```sh
dpkg-deb -I target/debian/biblia-sagrada_<versão>-1_amd64.deb | grep -i depends
dpkg-deb -c target/debian/biblia-sagrada_<versão>-1_amd64.deb

rpm -qp --requires target/release/rpmbuild/RPMS/x86_64/biblia-sagrada-<versão>-1.x86_64.rpm
rpm -qpl target/release/rpmbuild/RPMS/x86_64/biblia-sagrada-<versão>-1.x86_64.rpm

file "target/appimage/Bíblia Sagrada-<versão>-x86_64.AppImage"
```

**Nomes de arquivos esperados:**

| Pacote | Caminho |
| --- | --- |
| `.deb` | `target/debian/biblia-sagrada_<versão>-1_amd64.deb` |
| `.rpm` binário | `target/release/rpmbuild/RPMS/x86_64/biblia-sagrada-<versão>-1.x86_64.rpm` |
| `.rpm` fonte (opcional) | `target/release/rpmbuild/SRPMS/biblia-sagrada-<versão>-1.src.rpm` |
| AppImage | `target/appimage/Bíblia Sagrada-<versão>-x86_64.AppImage` |
| Windows ZIP (CI) | `biblia-sagrada-<versão>-x86_64-windows.zip` |
| macOS `.app` em ZIP (CI) | `biblia-sagrada-<versão>-macos.app.zip` |
| macOS `.dmg` (CI) | `biblia-sagrada-<versão>.dmg` |

O sufixo `-1` é a revisão padrão do `cargo-deb` e a release padrão do
`rpmbuild`. O asset de `1.0.0` (`biblia-sagrada_1.0.0_amd64.deb`, sem `-1`) veio
do empacotamento anterior; não assuma esse formato para a nova release.

> Se o ambiente não tiver FUSE (`libfuse.so.2` ausente, ainda que `/dev/fuse`
> exista), o appimagetool é executado com `--appimage-extract-and-run`. Isso foi
> verificado localmente na <versão>; o AppImage gerado é padrão e não depende dessa
> opção para quem o executa em uma distro com FUSE.

## 6. Tag e publicação no GitHub (automática via CI)

Com a versão bumpada e o PR mergeado na `main`, basta criar e empurrar a
tag anotada **idêntica** à versão do `Cargo.toml` (o job `version` reprova
tag divergente, #124):

```sh
git tag -a <versão> -m "Release <versão>"
git push origin <versão>
```

O workflow roda todos os jobs de pacote e o job `release` publica a GitHub
Release com `.deb`, `.rpm`, SRPM, AppImage, ZIP Windows, macOS `.app`/`.dmg`
e `.flatpak` (notas geradas automaticamente). Conferência final:

```sh
gh release view <versão>
gh run list --branch <versão> --limit 3
```

Depois, atualize o repositório APT (§7) e feche as issues da rodada no PR.

## 7. Checklist do coordenador

- [ ] `cargo fmt --all -- --check`
- [ ] `cargo clippy --all-targets -- -D warnings`
- [ ] `cargo test --locked`
- [ ] `scripts/check-version.sh` (Cargo ↔ `X-AppVersion` dos dois `.desktop`)
- [ ] `cargo build --release` e capturas de tela
- [ ] `cargo deb`, `cargo rpm build` e `scripts/make-appimage.sh`
- [ ] Jobs `windows`, `macos` e `flatpak` verdes no CI do PR
- [ ] `CHANGELOG.md` revisado com as issues da rodada
- [ ] PR mergeado, tag `<versão>` empurrada, Release do CI conferida
- [ ] APT atualizado (§8) e issues da rodada fechadas

## 8. Repositório APT (após a Release)

Baixe o `.deb` da Release recém-publicada e rode, numa branch `apt/<versão>`
a partir da `origin/main`:

```sh
APT_GPG_PRIVATE_KEY="$(cat <chave-privada>)" APT_GPG_KEYID=<keyid> \
  bash scripts/build-apt-repo.sh apt <deb-baixado>.deb
```

**Limpeza do pool (#186, automática no script):** o `build-apt-repo.sh`
remove do pool todo `.deb` cuja versão difira da publicada, de modo que o
repositório sirva **só a versão atual**. Não é preciso (nem se deve)
lembrar o `rm` manual de versões antigas; se algum `.deb` divergente
restar, o script **falha** na verificação pós-geração.

**Verificação pós-publicação obrigatória (#186):** depois de gerar,
compare o `Version:` esperado com o do `Packages`:

```sh
grep '^Version:' apt/dists/stable/main/binary-amd64/Packages
# esperado: exatamente a versão da release (ex.: 1.4.12-1)
```

Só então confira a assinatura do `InRelease` (`gpg --verify`), abra o PR
`apt: publicar <versão>`, mergeie e confira
`https://noejunior299.github.io/biblia-sagrada/apt` servindo a nova versão.
Detalhes e pré-requisitos em `docs/apt-repo.md`.
