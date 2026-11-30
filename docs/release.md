# Guia de release — biblia-sagrada

> **Status:** runbook atualizado em 2026-11-30 para a próxima release **1.3.0**.
> Nenhuma tag, release ou upload foi criado pelo agente de build. Executar os
> comandos de publicação somente após o coordenador confirmar que o código
> final está integrado, validado e commitado.

## 1. Estado atual verificado

- Tags no remoto (`git ls-remote --tags origin`): **`1.0.0`, `1.2.0`, `1.2.1`**.
  O padrão é a versão sem prefixo `v`, igual ao campo `version` do `Cargo.toml`.
- Release mais recente: tag `1.2.1`, título `# 📢 Version 1.2.1 - Release Notes`,
  com `.deb`, `.rpm` binário e SRPM.
- `Cargo.toml` / `Cargo.lock`: versão **`1.3.0`** (próxima release).
- Empacotamento Linux já configurado: `[package.metadata.deb]` e
  `[package.metadata.rpm]` no `Cargo.toml`, `.rpm/biblia-sagrada.spec` com
  `@@VERSION@@`/`@@RELEASE@@` (substituídos por `1.3.0`/`1` em tempo de build),
  entrada `.desktop` e ícones em 48/128/256 px + SVG.
- Ferramentas verificadas neste ambiente:
  - `cargo-deb 3.8.0` (`cargo deb --version`)
  - `cargo-rpm 0.8.0` (`cargo rpm version`)
  - `rpmbuild 4.18.2` (`rpmbuild --version`, via `apt-get install -y rpm`)
- Outros formatos (AppImage, Flatpak, Windows, macOS) **não existem ainda**:
  ver `docs/packaging-roadmap.md` (issue #29).

> Atenção: `cargo rpm --help` e `-h` retornam exit 1 nesta versão do cargo-rpm
> (quirk do abscissa). Use `cargo rpm help` / `cargo rpm help build` /
> `cargo rpm version`.

## 2. Pré-requisitos

```sh
export PATH="$HOME/.cargo/bin:$PATH"
cd /root/.local/share/opencode/worktree/81988c/desktop-icon

cargo deb --version   # cargo-deb 3.8.0
cargo rpm version     # cargo-rpm 0.8.0
rpmbuild --version    # RPM version 4.18.2
```

- Árvore de trabalho limpa e todas as alterações commitadas (`git status`,
  `git log -1`).
- CI verde em `.github/workflows/ci.yml` (issue #28):
  `cargo fmt --all -- --check`, `cargo clippy --all-targets -- -D warnings`,
  `cargo test --locked`, `cargo deb` e `cargo rpm build`.
- Versão `1.3.0` já aplicada em `[package]` do `Cargo.toml`, `Cargo.lock` e na
  entrada `.desktop` (`Version=1.3.0`). Se um validador Freedesktop exigir o
  número da especificação do formato, use `Version=1.0` e registre a versão do
  app em `X-AppVersion=1.3.0`; isso não altera os pacotes.
- Runtime declarado pelo `.deb` (`[package.metadata.deb].depends`):
  `libx11-6`, `libxkbcommon0`, `libwayland-client0`, `libasound2`, `libgtk-3-0`.
  Equivalentes típicos no Fedora/RHEL para o `.rpm`: `libX11`, `libxkbcommon`,
  `libwayland`, `alsa-lib`, `gtk3` (ver `Requires` no spec).

## 3. CI e artefatos

O workflow `.github/workflows/ci.yml` roda em todo `push` e `pull_request` e
faz upload dos pacotes como artefatos de CI (`actions/upload-artifact@v4`):

| Job | Comando | Artefato |
| --- | --- | --- |
| `fmt` | `cargo fmt --all -- --check` | — |
| `clippy` | `cargo clippy --all-targets -- -D warnings` | — |
| `test` | `xvfb-run -a cargo test --locked` | — |
| `deb` | `cargo deb` | `biblia-sagrada-deb` (`target/debian/*.deb`) |
| `rpm` | `cargo rpm build` | `biblia-sagrada-rpm` (RPMS/SRPMS) |

Não há action de publicação automática: baixe os artefatos e anexe-os à
Release manualmente, conforme a §6. Isso vale também para os formatos futuros
do roadmap.

## 4. Configuração de empacotamento (já existente)

`cargo rpm build` exige `.rpm/biblia-sagrada.spec` **e** `[package.metadata.rpm]`
no `Cargo.toml`; ambos já estão presentes. Não rode `cargo rpm init`: ele
apende metadata ao `Cargo.toml` e sobrescreve ajustes feitos à mão.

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
# saída: target/debian/biblia-sagrada_1.3.0-1_amd64.deb

# RPM (.rpm) — o cargo-rpm já compila em modo release
cargo rpm build
# saída: target/release/rpmbuild/RPMS/x86_64/biblia-sagrada-1.3.0-1.x86_64.rpm
# fonte: target/release/rpmbuild/SRPMS/biblia-sagrada-1.3.0-1.src.rpm
```

Conferências rápidas antes de publicar:

```sh
dpkg-deb -I target/debian/biblia-sagrada_1.3.0-1_amd64.deb | grep -i depends
dpkg-deb -c target/debian/biblia-sagrada_1.3.0-1_amd64.deb

rpm -qp --requires target/release/rpmbuild/RPMS/x86_64/biblia-sagrada-1.3.0-1.x86_64.rpm
rpm -qpl target/release/rpmbuild/RPMS/x86_64/biblia-sagrada-1.3.0-1.x86_64.rpm
```

**Nomes de arquivos esperados** (padrão validado nas releases 1.2.0 e 1.2.1):

| Pacote | Caminho |
| --- | --- |
| `.deb` | `target/debian/biblia-sagrada_1.3.0-1_amd64.deb` |
| `.rpm` binário | `target/release/rpmbuild/RPMS/x86_64/biblia-sagrada-1.3.0-1.x86_64.rpm` |
| `.rpm` fonte (opcional) | `target/release/rpmbuild/SRPMS/biblia-sagrada-1.3.0-1.src.rpm` |

O sufixo `-1` é a revisão padrão do `cargo-deb` e a release padrão do
`rpmbuild`. O asset de `1.0.0` (`biblia-sagrada_1.0.0_amd64.deb`, sem `-1`) veio
do empacotamento anterior; não assuma esse formato para a nova release.

## 6. Tag e publicação no GitHub (somente coordenador)

```sh
git tag -a 1.3.0 -m "Release 1.3.0"
git push origin 1.3.0

gh release create 1.3.0 \
  target/debian/biblia-sagrada_1.3.0-1_amd64.deb \
  target/release/rpmbuild/RPMS/x86_64/biblia-sagrada-1.3.0-1.x86_64.rpm \
  target/release/rpmbuild/SRPMS/biblia-sagrada-1.3.0-1.src.rpm \
  --title "# 📢 Version 1.3.0 - Release Notes" \
  --notes "Leitura offline da Bíblia Sagrada King James em Português. Busca, favoritos, anotações, referências e histórico — veja CHANGELOG.md. Pacotes: .deb (Debian/Ubuntu) e .rpm (Fedora/RHEL)."
```

Se não quiser publicar o SRPM, remova a terceira linha de arquivo. Quando os
formatos do `docs/packaging-roadmap.md` existirem, anexe-os aqui também — a
publicação continua manual. Conferência final:

```sh
gh release view
gh release list
```

## 7. Checklist do coordenador

- [ ] `cargo fmt --all -- --check`
- [ ] `cargo clippy --all-targets -- -D warnings`
- [ ] `cargo test --locked`
- [ ] `cargo build --release` e capturas de tela
- [ ] `cargo deb` e `cargo rpm build`
- [ ] `CHANGELOG.md` revisado com as issues #18–#44
- [ ] PR, merge, tag `1.3.0`, release com pacotes e fechamento das issues
