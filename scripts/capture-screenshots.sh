#!/usr/bin/env bash
# Captura as telas do aplicativo em execução, sob um servidor X virtual.
# Uso: scripts/capture-screenshots.sh [binario] [diretorio-de-saida]
set -euo pipefail

BIN="${1:-target/release/biblia-sagrada}"
OUT="${2:-docs/screenshots}"
DISPLAY_NUM="${DISPLAY_NUM:-99}"

if [[ ! -x "$BIN" ]]; then
  echo "Binário não encontrado: $BIN" >&2
  exit 1
fi

mkdir -p "$OUT" /tmp/opencode
export DISPLAY=":${DISPLAY_NUM}"
export LIBGL_ALWAYS_SOFTWARE=1

Xvfb "$DISPLAY" -screen 0 1440x1000x24 -nolisten tcp >/tmp/opencode/xvfb.log 2>&1 &
XVFB_PID=$!
trap 'kill "$XVFB_PID" 2>/dev/null || true' EXIT
sleep 1

capture() {
  local pagina="$1" arquivo="$2" termo="${3:-Deus}" tema="${4:-claro}"
  echo "Capturando: $arquivo ($pagina, $tema)"
  BIBLIA_DEMO=1 BIBLIA_DEMO_PAGE="$pagina" BIBLIA_DEMO_TERM="$termo" \
    BIBLIA_DEMO_TEMA="$tema" \
    "$BIN" >"/tmp/opencode/app-$arquivo.log" 2>&1 &
  local app_pid=$!
  sleep 4
  import -display "$DISPLAY" -window root "$OUT/$arquivo.png"
  # A janela do app tem 1280x820; remova o fundo preto do Xvfb.
  convert "$OUT/$arquivo.png" -crop 1280x820+0+0 +repage "$OUT/$arquivo.png"
  kill "$app_pid" 2>/dev/null || true
  wait "$app_pid" 2>/dev/null || true
}

for pagina in inicio biblia busca favoritos anotacoes configuracoes; do
  capture "$pagina" "$pagina"
done

# Busca por referência direta (Gênesis 5, versículo 2).
capture busca referencia "Gênesis 5,2"
# Tema escuro, para conferir as cores dos selects e campos.
capture busca busca-escuro "Deus" "escuro"

echo "Screenshots salvos em $OUT"
