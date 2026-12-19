#!/usr/bin/env bash
# Sobe a versão do aplicativo em todos os lugares sincronizados.
#
# Uso: scripts/bump-version.sh <versão>        ex.: scripts/bump-version.sh 1.5.0
#
# Atualiza:
#   - Cargo.toml            ([package].version)
#   - Cargo.lock            (entrada do próprio pacote, sem recompilar)
#   - assets/biblia-sagrada.desktop e .rpm/biblia-sagrada.desktop (X-AppVersion)
#
# Ao final roda scripts/check-version.sh para provar que os três lugares
# batem. A tag e a seção do CHANGELOG continuam manuais (docs/release.md):
# o script não cria tag nem commit.
set -euo pipefail

cd "$(dirname "${BASH_SOURCE[0]}")/.."

NOVA="${1:-}"
if [[ -z "$NOVA" ]]; then
  echo "uso: scripts/bump-version.sh <versão>   (ex.: 1.5.0)" >&2
  exit 2
fi
if ! [[ "$NOVA" =~ ^[0-9]+\.[0-9]+\.[0-9]+([-+][0-9A-Za-z.-]+)?$ ]]; then
  echo "erro: '$NOVA' não é uma versão semver (ex.: 1.5.0)" >&2
  exit 2
fi

ATUAL="$(scripts/version.sh)"
if [[ "$ATUAL" == "$NOVA" ]]; then
  echo "versão já é $NOVA"
  exit 0
fi

# Cargo.toml: só a primeira `version` (a de [package]).
python3 - "$NOVA" <<'PY'
import re, sys
nova = sys.argv[1]
s = open('Cargo.toml').read()
s2, n = re.subn(r'(?m)^version = "[^"]+"', f'version = "{nova}"', s, count=1)
assert n == 1, 'version de [package] não encontrada'
open('Cargo.toml','w').write(s2)
PY

# Cargo.lock: entrada do próprio pacote (nome fixo e único).
python3 - "$NOVA" <<'PY'
import re, sys
nova = sys.argv[1]
s = open('Cargo.lock').read()
s2, n = re.subn(r'(\[\[package\]\]\nname = "biblia-sagrada"\nversion = ")[^"]+(")', r'\g<1>' + nova + r'\g<2>', s)
assert n == 1, 'entrada biblia-sagrada do Cargo.lock não encontrada'
open('Cargo.lock','w').write(s2)
PY

# Desktop files: X-AppVersion.
for desktop in assets/biblia-sagrada.desktop .rpm/biblia-sagrada.desktop; do
  [[ -f "$desktop" ]] || continue
  sed -i "s/^X-AppVersion=.*/X-AppVersion=${NOVA}/" "$desktop"
done

# Prova final: VERSION == CARGO_PKG_VERSION == X-AppVersion dos .desktop.
CARGO_PKG_VERSION="$NOVA" VERSION="$NOVA" scripts/check-version.sh

cat <<EOF

Versão ${ATUAL} → ${NOVA} aplicada em Cargo.toml, Cargo.lock e .desktop.
Próximos passos (docs/release.md): atualizar o CHANGELOG e commitar;
depois tag ${NOVA} + push da tag publica a release.
EOF
