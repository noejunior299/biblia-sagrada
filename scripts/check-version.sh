#!/usr/bin/env bash
# Verifica que env.VERSION == CARGO_PKG_VERSION (issue #52).
#
#   VERSION            versão exportada no CI, derivada de Cargo.toml
#                      (scripts/version.sh); se ausente, é derivada aqui.
#   CARGO_PKG_VERSION  versão que o Cargo usa para o pacote; se ausente,
#                      é obtida de `cargo metadata` (a mesma origem de
#                      env!("CARGO_PKG_VERSION")) e, em último caso,
#                      derivada de Cargo.toml por scripts/version.sh.
#
# Uso: scripts/check-version.sh
set -euo pipefail

cd "$(dirname "${BASH_SOURCE[0]}")/.."

erro() { printf '[check-version] ERRO: %s\n' "$*" >&2; exit 1; }

# VERSION (env.VERSION); se não exportada, deriva de Cargo.toml.
if [[ -z "${VERSION:-}" ]]; then
  VERSION="$(scripts/version.sh)"
fi

# CARGO_PKG_VERSION; se não exportada, pergunta ao próprio Cargo.
if [[ -z "${CARGO_PKG_VERSION:-}" ]]; then
  if command -v cargo >/dev/null 2>&1 && command -v jq >/dev/null 2>&1; then
    # `--no-deps`: apenas o pacote do workspace; `.packages[0].version`
    # é o mesmo campo que o Cargo expõe como CARGO_PKG_VERSION.
    CARGO_PKG_VERSION="$(
      cargo metadata --format-version 1 --no-deps 2>/dev/null \
        | jq -r '.packages[0].version // empty'
    )"
  fi
fi
if [[ -z "${CARGO_PKG_VERSION:-}" ]]; then
  CARGO_PKG_VERSION="$(scripts/version.sh)"
fi

printf '[check-version] VERSION=%s\n' "${VERSION}"
printf '[check-version] CARGO_PKG_VERSION=%s\n' "${CARGO_PKG_VERSION}"

if [[ "${VERSION}" != "${CARGO_PKG_VERSION}" ]]; then
  erro "env.VERSION (${VERSION}) != CARGO_PKG_VERSION (${CARGO_PKG_VERSION}); VERSION deve ser derivado de Cargo.toml ([package].version)"
fi

# #133: os .desktop declaram a versão do app em X-AppVersion (bump manual);
# conferir assets/ e .rpm/ contra VERSION para não esquecer nenhum dos dois.
for desktop in assets/biblia-sagrada.desktop .rpm/biblia-sagrada.desktop; do
  versao_desktop="$(sed -n 's/^X-AppVersion=//p' "${desktop}" | head -n 1)"
  printf '[check-version] X-AppVersion (%s)=%s\n' "${desktop}" "${versao_desktop}"
  if [[ -z "${versao_desktop}" ]]; then
    erro "${desktop} sem X-AppVersion"
  fi
  if [[ "${versao_desktop}" != "${VERSION}" ]]; then
    erro "X-AppVersion de ${desktop} (${versao_desktop}) != VERSION (${VERSION}); atualize no bump de versão"
  fi
done

printf '[check-version] OK: env.VERSION == CARGO_PKG_VERSION == %s\n' "${VERSION}"
