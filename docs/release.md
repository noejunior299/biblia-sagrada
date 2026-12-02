# Guia de release — biblia-sagrada

> **Status:** runbook atualizado em 2026-12-01 para a próxima release **1.4.0**.
> Nenhuma tag, release ou upload foi criado pelo agente de build. Executar os
> comandos de publicação somente após o coordenador confirmar que o código
> final está integrado, validado e commitado.

## 1. Estado atual verificado

- Tags no remoto (`git ls-remote --tags origin`): **`1.0.0`, `1.2.0`,
  `1.2.1`, `1.3.0`**. O padrão é a versão sem prefixo `v`, igual ao campo
  `version` do `Cargo.toml`.
- Release mais recente: tag `1.3.0`, título `# 📢 Version 1.3.0 - Release Notes`
  (2026-11-30), com `.deb`, `.rpm` binário e SRPM.
- Próxima versão: **1.4.0** (contrato `docs/final-seven-contract.md`). A versão
  precisa estar atualizada em `Cargo.toml`, `Cargo.lock`, nos dois `.desktop`
  (`X-AppVersion=1.4.0`) e no workflow (env `VERSION`).
- Empacotamento Linux: `[package.metadata.deb]` e `[package.metadata.rpm]` no
  `Cargo.toml`, `.rpm/biblia-sagrada.spec` com `@@VERSION@@`/`@@RELEASE@@`,
  entrada `.desktop` e ícones em 48/128/256 px + SVG.
- Novos artefatos da 1.4.0: AppImage (script local/CI), ZIP Windows e
  `.app`/`.dmg` macOS (CI). Ver `docs/packaging-roadmap.md`.

> Atenção: `cargo rpm --help` e `-h` retornam exit 1 nesta versão do cargo-rpm
> (quirk do abscissa). Use `cargo rpm help` / `cargo rpm help build` /
> `cargo rpm version`.

## 2. Pré-requisitos

```sh
export PATH="$HOME/.cargo/bin:$PATH"
cd /root/.local/share/opencode/worktree/81988c/desktop-icon

cargo deb --version   # cargo-deb 3.8.0
cargo rpm version     # cargo-rpm 0.8.0
rpmbuild --version    # RPM version 4.18.2 (via apt-get install -y rpm)
curl --version        # necessário para baixar o appimagetool
```

- Árvore de trabalho limpa e todas as alterações commitadas (`git status`,
  `git log -1`).
- CI verde em `.github/workflows/ci.yml`: `fmt`, `clippy`, `test`, `deb`, `rpm`,
  `appimage`, `windows` e `macos`.
- A entrada `.desktop` mantém `Version=1.0` (especificação Freedesktop.org) e
  declara a versão do app em `X-AppVersion=1.4.0`. Isso não altera os pacotes.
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

Não há publicação automática: baixe os artefatos e anexe-os à Release
manualmente, conforme a §6. macOS exige runner macOS (não é possível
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
# saída: target/debian/biblia-sagrada_1.4.0-1_amd64.deb

# RPM (.rpm) — o cargo-rpm já compila em modo release
cargo rpm build
# saída: target/release/rpmbuild/RPMS/x86_64/biblia-sagrada-1.4.0-1.x86_64.rpm
# fonte: target/release/rpmbuild/SRPMS/biblia-sagrada-1.4.0-1.src.rpm

# AppImage (Linux universal; compila em release e baixa o appimagetool)
scripts/make-appimage.sh
# saída: target/appimage/biblia-sagrada-1.4.0-x86_64.AppImage
# SMOKE_TEST=1 scripts/make-appimage.sh  # valida inicialização sob Xvfb

# Windows e macOS: gerados nos jobs windows/macos do GitHub Actions.
# Para reproduzir localmente, use um runner do mesmo sistema operacional.
```

Conferências rápidas antes de publicar:

```sh
dpkg-deb -I target/debian/biblia-sagrada_1.4.0-1_amd64.deb | grep -i depends
dpkg-deb -c target/debian/biblia-sagrada_1.4.0-1_amd64.deb

rpm -qp --requires target/release/rpmbuild/RPMS/x86_64/biblia-sagrada-1.4.0-1.x86_64.rpm
rpm -qpl target/release/rpmbuild/RPMS/x86_64/biblia-sagrada-1.4.0-1.x86_64.rpm

file target/appimage/biblia-sagrada-1.4.0-x86_64.AppImage
```

**Nomes de arquivos esperados:**

| Pacote | Caminho |
| --- | --- |
| `.deb` | `target/debian/biblia-sagrada_1.4.0-1_amd64.deb` |
| `.rpm` binário | `target/release/rpmbuild/RPMS/x86_64/biblia-sagrada-1.4.0-1.x86_64.rpm` |
| `.rpm` fonte (opcional) | `target/release/rpmbuild/SRPMS/biblia-sagrada-1.4.0-1.src.rpm` |
| AppImage | `target/appimage/biblia-sagrada-1.4.0-x86_64.AppImage` |
| Windows ZIP (CI) | `biblia-sagrada-1.4.0-x86_64-windows.zip` |
| macOS `.app` em ZIP (CI) | `biblia-sagrada-1.4.0-macos.app.zip` |
| macOS `.dmg` (CI) | `biblia-sagrada-1.4.0.dmg` |

O sufixo `-1` é a revisão padrão do `cargo-deb` e a release padrão do
`rpmbuild`. O asset de `1.0.0` (`biblia-sagrada_1.0.0_amd64.deb`, sem `-1`) veio
do empacotamento anterior; não assuma esse formato para a nova release.

> Se o ambiente não tiver FUSE (`libfuse.so.2` ausente, ainda que `/dev/fuse`
> exista), o appimagetool é executado com `--appimage-extract-and-run`. Isso foi
> verificado localmente na 1.4.0; o AppImage gerado é padrão e não depende dessa
> opção para quem o executa em uma distro com FUSE.

## 6. Tag e publicação no GitHub (somente coordenador)

Baixe os artefatos dos jobs `deb`, `rpm`, `appimage`, `windows` e `macos` e
coloque-os em um mesmo diretório antes de rodar:

```sh
git tag -a 1.4.0 -m "Release 1.4.0"
git push origin 1.4.0

gh release create 1.4.0 \
  target/debian/biblia-sagrada_1.4.0-1_amd64.deb \
  target/release/rpmbuild/RPMS/x86_64/biblia-sagrada-1.4.0-1.x86_64.rpm \
  target/release/rpmbuild/SRPMS/biblia-sagrada-1.4.0-1.src.rpm \
  target/appimage/biblia-sagrada-1.4.0-x86_64.AppImage \
  biblia-sagrada-1.4.0-x86_64-windows.zip \
  biblia-sagrada-1.4.0-macos.app.zip \
  biblia-sagrada-1.4.0.dmg \
  --title "# 📢 Version 1.4.0 - Release Notes" \
  --notes "Leitura offline da Bíblia Sagrada King James em Português. Busca, favoritos, anotações, referências, histórico, impressão e compartilhamento — veja CHANGELOG.md. Pacotes: .deb, .rpm, AppImage (Linux), ZIP (Windows) e .app/.dmg (macOS)."
```

Se não quiser publicar o SRPM, remova a terceira linha de arquivo. A publicação
continua manual; o CI apenas faz upload de artefatos. Conferência final:

```sh
gh release view
gh release list
```

## 7. Checklist do coordenador

- [ ] `cargo fmt --all -- --check`
- [ ] `cargo clippy --all-targets -- -D warnings`
- [ ] `cargo test --locked`
- [ ] `cargo build --release` e capturas de tela
- [ ] `cargo deb`, `cargo rpm build` e `scripts/make-appimage.sh`
- [ ] Jobs `windows` e `macos` verdes, com artefatos baixados
- [ ] `CHANGELOG.md` revisado com as issues #28/#29/#30/#32/#38/#41/#42
- [ ] PR, merge, tag `1.4.0`, release com todos os pacotes e fechamento das issues
