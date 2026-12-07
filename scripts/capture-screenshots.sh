#!/usr/bin/env bash
# Captura as telas do aplicativo em execução, sob um servidor X virtual.
# Compatível com o biblia-sagrada 1.3.0 (mesmas variáveis BIBLIA_DEMO* usadas
# desde a migração Rust). A versão é lida do Cargo.toml apenas para registro.
#
# Uso: scripts/capture-screenshots.sh [binario] [diretorio-de-saida]
#
# Variáveis de ambiente:
#   DISPLAY_NUM       número do display Xvfb (padrão: 99)
#   BIBLIA_DEMO_TEMA  tema padrão das capturas: claro|escuro|sistema (padrão: claro)
set -euo pipefail

BIN="${1:-target/release/biblia-sagrada}"
OUT="${2:-docs/screenshots}"
DISPLAY_NUM="${DISPLAY_NUM:-99}"
TEMA_PADRAO="${BIBLIA_DEMO_TEMA:-claro}"

if [[ ! -x "$BIN" ]]; then
  echo "Binário não encontrado: $BIN" >&2
  exit 1
fi

VERSAO="$(sed -n 's/^version = "\([^"]*\)"/\1/p' Cargo.toml 2>/dev/null | head -n1 || true)"
echo "Capturando biblia-sagrada ${VERSAO:-1.3.0} — tema padrão: $TEMA_PADRAO"

mkdir -p "$OUT" /tmp/opencode
export DISPLAY=":${DISPLAY_NUM}"
export LIBGL_ALWAYS_SOFTWARE=1

Xvfb "$DISPLAY" -screen 0 1440x1000x24 -nolisten tcp >/tmp/opencode/xvfb.log 2>&1 &
XVFB_PID=$!
trap 'kill "$XVFB_PID" 2>/dev/null || true' EXIT
sleep 1

capture() {
  local pagina="$1" arquivo="$2" termo="${3:-Deus}" tema="${4:-$TEMA_PADRAO}"
  local pagina_env="$pagina"
  local -a extra=()
  # "sobre" é um modal, não uma página navegável.
  if [[ "$pagina" == "sobre" ]]; then
    pagina_env="inicio"
    extra=(BIBLIA_DEMO_SOBRE=1)
  fi
  echo "Capturando: $arquivo ($pagina, $tema)"
  env "${extra[@]}" BIBLIA_DEMO=1 BIBLIA_DEMO_PAGE="$pagina_env" BIBLIA_DEMO_TERM="$termo" \
    BIBLIA_DEMO_TEMA="$tema" \
    "$BIN" >"/tmp/opencode/app-$arquivo.log" 2>&1 &
  local app_pid=$!
  sleep 5
  import -display "$DISPLAY" -window root "$OUT/$arquivo.png"
  # A janela do app tem 1280x820; remova o fundo preto do Xvfb.
  convert "$OUT/$arquivo.png" -crop 1280x820+0+0 +repage "$OUT/$arquivo.png"
  kill "$app_pid" 2>/dev/null || true
  wait "$app_pid" 2>/dev/null || true
}

# BIBLIA_DEMO_PAGES permite capturar só algumas telas (ex.: "favoritos biblia planos").
PAGINAS="${BIBLIA_DEMO_PAGES:-inicio biblia busca favoritos planos anotacoes historico configuracoes}"
for pagina in $PAGINAS; do
  capture "$pagina" "$pagina"
done

if [[ -z "${BIBLIA_DEMO_PAGES:-}" ]]; then
  # Busca por referência direta (Gênesis 5, versículo 2).
  capture busca referencia "Gênesis 5,2"
  # Tema escuro, para conferir as cores dos selects e campos.
  capture busca busca-escuro "Deus" "escuro"
fi

echo "Screenshots salvos em $OUT"
