#!/usr/bin/env bash
# Imprime a versão do pacote lida de Cargo.toml ([package].version).
#
# Fonte única de verdade para VERSION no CI (issue #52): nada de versão
# hardcoded. A mesma versão que o Cargo usa para CARGO_PKG_VERSION.
#
# Uso: scripts/version.sh
set -euo pipefail

cd "$(dirname "${BASH_SOURCE[0]}")/.."

versao="$(
  awk '
    # Seção [package]: começa em "[package]" e termina na próxima seção "[...]".
    /^\[package\][[:space:]]*$/ { in_pkg=1; next }
    /^\[/                       { in_pkg=0 }
    in_pkg && $1 == "version" {
      # version = "1.4.1"
      match($0, /"[^"]*"/)
      if (RSTART > 0) {
        print substr($0, RSTART + 1, RLENGTH - 2)
        exit
      }
    }
  ' Cargo.toml
)"

if [[ -z "${versao}" ]]; then
  echo "ERRO: não foi possível ler [package].version de Cargo.toml" >&2
  exit 1
fi

printf '%s\n' "${versao}"
