#!/usr/bin/env bash
# Captura as seis telas do aplicativo em execução, sob um servidor X virtual.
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

for page in inicio biblia busca favoritos anotacoes configuracoes; do
  echo "Capturando: $page"
  BIBLIA_DEMO=1 BIBLIA_DEMO_PAGE="$page" "$BIN" >"/tmp/opencode/app-$page.log" 2>&1 &
  APP_PID=$!
  sleep 4
  import -display "$DISPLAY" -window root "$OUT/$page.png"
  # A janela do app tem 1280x820; remova o fundo preto do Xvfb.
  convert "$OUT/$page.png" -crop 1280x820+0+0 +repage "$OUT/$page.png"
  kill "$APP_PID" 2>/dev/null || true
  wait "$APP_PID" 2>/dev/null || true
done

echo "Screenshots salvos em $OUT"
