# Guia de release — biblia-sagrada

> **Status:** runbook preparatório (2026-11-30). Nenhuma tag, release ou upload foi criado.
> Executar somente após o coordenador confirmar que o código final está pronto.

## 1. Estado atual verificado

- Tags no remoto (`git ls-remote --tags origin`): **apenas `1.0.0`**.
- Release atual: tag `1.0.0`, título `# 📢 Version 1.1.0 - Release Notes`, com o asset
  `biblia-sagrada_1.0.0_amd64.deb` (~97 MB).
- `Cargo.toml` está na versão `1.0.0`.
- Ferramentas instaladas e verificadas neste ambiente:
  - `cargo-deb 3.8.0` (`cargo deb --version`)
  - `cargo-rpm 0.8.0` (`cargo rpm version`)
  - `rpmbuild 4.18.2` (`rpmbuild --version`), instalado com `apt-get install -y rpm`
- **Versão escolhida: `1.2.1`** (tag `1.2.1`). Não existe tag `1.2.1` nem `v1.2.1`.
  O prefixo `v` foi evitado para manter o padrão da única tag existente (`1.0.0`) e do
  campo `version` do `Cargo.toml`. Se o coordenador preferir `v1.2.1`, basta trocar a tag
  em todos os comandos abaixo (os nomes dos arquivos não mudam).

## 2. Pré-requisitos

```sh
export PATH="$HOME/.cargo/bin:$PATH"
cd /root/.local/share/opencode/worktree/81988c/rust-polish

cargo deb --version   # cargo-deb 3.8.0
cargo rpm version     # cargo-rpm 0.8.0
rpmbuild --version    # RPM version 4.18.2
```

- Árvore de trabalho limpa e todas as alterações de código commitadas (`git status`, `git log -1`).
- Ajustar `version = "1.2.1"` em `[package]` no `Cargo.toml` (se ainda não estiver);
  o `Cargo.lock` é atualizado automaticamente pelos comandos Cargo.
- **Runtime declarado pelo `.deb`** (`[package.metadata.deb].depends`):
  `libx11-6`, `libxkbcommon0`, `libwayland-client0`, `libasound2`, `libgtk-3-0`.
  Equivalentes típicos no Fedora/RHEL para o `.rpm`: `libX11`, `libxkbcommon`,
  `libwayland`, `alsa-lib`, `gtk3` (ver §3).

> Atenção: `cargo rpm --help` e `-h` retornam exit 1 nesta versão do cargo-rpm (quirk do
> abscissa). Use `cargo rpm help` / `cargo rpm help build` / `cargo rpm version`.

## 3. Configuração RPM (ainda não existe no worktree)

`cargo rpm build` exige `.rpm/biblia-sagrada.spec` **e** `[package.metadata.rpm]` no
`Cargo.toml`. O comando `cargo rpm init` cria ambos, mas **apende metadata ao
`Cargo.toml`** — por isso deve ser executado só depois que os outros agents terminarem
as edições, ou a metadata deve ser adicionada manualmente:

```sh
cargo rpm init   # uma vez; cria .rpm/biblia-sagrada.spec e atualiza Cargo.toml
```

Metadata que ele adiciona ao final do `Cargo.toml` (equivalente ao esperado):

```toml
[package.metadata.rpm]
package = "biblia-sagrada"

[package.metadata.rpm.cargo]
buildflags = ["--release"]

[package.metadata.rpm.targets]
biblia-sagrada = { path = "/usr/bin/biblia-sagrada" }
```

O spec gerado usa `@@VERSION@@`/`@@RELEASE@@` (substituídos por `1.2.1`/`1` em tempo de
build) e inclui apenas `%{_bindir}/*`. Recomenda-se ajustar `.rpm/biblia-sagrada.spec`
para declarar as dependências de runtime e, se desejar, os ícones:

```spec
Requires: libX11, libxkbcommon, libwayland, alsa-lib, gtk3

%files
%defattr(-,root,root,-)
%{_bindir}/*
%{_datadir}/icons/hicolor/256x256/apps/biblia-sagrada.png
%{_datadir}/icons/hicolor/scalable/apps/biblia-sagrada.svg
```

Para incluir os ícones no RPM, copie-os para `.rpm/` e registre em `Cargo.toml` (as chaves
são nomes de arquivos dentro de `.rpm/`):

```toml
[package.metadata.rpm.files."icon-256.png"]
path = "/usr/share/icons/hicolor/256x256/apps/biblia-sagrada.png"

[package.metadata.rpm.files."icon.svg"]
path = "/usr/share/icons/hicolor/scalable/apps/biblia-sagrada.svg"
```

As chaves devem ser os nomes reais dos arquivos dentro de `.rpm/`; o `cargo-rpm`
faz `rpm_config_dir.join(chave)` e falha com `I/O error` se o arquivo não existir.

## 4. Build dos pacotes

```sh
# Debian (.deb) — o cargo-deb já compila em modo release
cargo deb
# saída: target/debian/biblia-sagrada_1.2.1-1_amd64.deb

# RPM (.rpm) — o cargo-rpm já compila em modo release
cargo rpm build
# saída: target/release/rpmbuild/RPMS/x86_64/biblia-sagrada-1.2.1-1.x86_64.rpm
# fonte: target/release/rpmbuild/SRPMS/biblia-sagrada-1.2.1-1.src.rpm
```

Conferências rápidas antes de publicar:

```sh
dpkg-deb -I target/debian/biblia-sagrada_1.2.1-1_amd64.deb | grep -i depends
dpkg-deb -c target/debian/biblia-sagrada_1.2.1-1_amd64.deb

rpm -qp --requires target/release/rpmbuild/RPMS/x86_64/biblia-sagrada-1.2.1-1.x86_64.rpm
rpm -qpl target/release/rpmbuild/RPMS/x86_64/biblia-sagrada-1.2.1-1.x86_64.rpm
```

**Nomes de arquivos esperados** (validados com build de teste em `/tmp`, com versão 1.2.1):

| Pacote | Caminho |
| --- | --- |
| `.deb` | `target/debian/biblia-sagrada_1.2.1-1_amd64.deb` |
| `.rpm` binário | `target/release/rpmbuild/RPMS/x86_64/biblia-sagrada-1.2.1-1.x86_64.rpm` |
| `.rpm` fonte (opcional) | `target/release/rpmbuild/SRPMS/biblia-sagrada-1.2.1-1.src.rpm` |

O sufixo `-1` é a revisão padrão do `cargo-deb` e a release padrão do `rpmbuild`.
O asset antigo (`biblia-sagrada_1.0.0_amd64.deb`, sem `-1`) veio do empacotamento anterior;
não assuma esse formato para a nova release.

## 5. Tag e publicação no GitHub

```sh
git tag -a 1.2.1 -m "Release 1.2.1"
git push origin 1.2.1

gh release create 1.2.1 \
  target/debian/biblia-sagrada_1.2.1-1_amd64.deb \
  target/release/rpmbuild/RPMS/x86_64/biblia-sagrada-1.2.1-1.x86_64.rpm \
  target/release/rpmbuild/SRPMS/biblia-sagrada-1.2.1-1.src.rpm \
  --title "# 📢 Version 1.2.1 - Release Notes" \
  --notes "Leitura offline da Bíblia Sagrada King James Atualizada: busca, favoritos e anotações. Pacotes: .deb (Debian/Ubuntu) e .rpm (Fedora/RHEL)."
```

Se não quiser publicar o SRPM, remova a terceira linha de arquivo. Conferência final:

```sh
gh release view
gh release list
```
