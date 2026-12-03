#!/usr/bin/env bash
# Gera o AppImage x86_64 da Bíblia Sagrada (issue #29).
#
# Uso: scripts/make-appimage.sh
#
# Saída: target/appimage/biblia-sagrada-<VERSAO>-x86_64.AppImage
#
# Variáveis de ambiente:
#   VERSAO                 versão do artefato (padrão: VERSION ou versão de
#                          Cargo.toml, via scripts/version.sh; issue #52)
#   VERSION                alternativa a VERSAO (usada pelo CI: env.VERSION)
#   APPIMAGETOOL_URL       URL do appimagetool (padrão: release "continuous")
#   APPIMAGETOOL            caminho de um appimagetool já baixado
#   SMOKE_TEST=1           após gerar, tenta iniciar o AppImage sob Xvfb
#   BIBLIA_SKIP_BUILD=1    reutiliza target/release/biblia-sagrada (diagnóstico)
#
# Se o FUSE não estiver disponível, o script usa --appimage-extract-and-run
# tanto para o appimagetool quanto para o smoke test.
set -euo pipefail

cd "$(dirname "${BASH_SOURCE[0]}")/.."

# Versão do artefato (issue #52): sem hardcode; VERSAO > VERSION > Cargo.toml.
if [[ -z "${VERSAO:-}" ]]; then
  VERSAO="${VERSION:-$(scripts/version.sh)}"
fi
ARQUIVO="biblia-sagrada-${VERSAO}-x86_64.AppImage"
APPDIR="target/appimage/AppDir"
SAIDA="target/appimage/${ARQUIVO}"
FERRAMENTAS="target/appimage/tools"
APPIMAGETOOL_URL="${APPIMAGETOOL_URL:-https://github.com/AppImage/AppImageKit/releases/download/continuous/appimagetool-x86_64.AppImage}"
APPIMAGETOOL="${APPIMAGETOOL:-$FERRAMENTAS/appimagetool-x86_64.AppImage}"

log() { printf '[appimage] %s\n' "$*"; }
erro() { printf '[appimage] ERRO: %s\n' "$*" >&2; exit 1; }

# Executa um AppImage e, se o erro for falta de FUSE, repete com
# --appimage-extract-and-run. --appimage-version não serve para detectar FUSE:
# o runtime responde a essa opção antes de montar o squashfs.
run_appimage() {
  local ferramenta="$1"
  local saida status
  shift
  if saida="$("$ferramenta" "$@" 2>&1)"; then
    printf '%s\n' "$saida"
    return 0
  fi
  status=$?
  if grep -qiE 'libfuse|fuse to run|require fuse|dlopen' <<<"$saida"; then
    log "FUSE indisponível: usando --appimage-extract-and-run"
    "$ferramenta" --appimage-extract-and-run "$@"
    return $?
  fi
  printf '%s\n' "$saida" >&2
  return "$status"
}

for arquivo in assets/biblia-sagrada.desktop assets/icon-256.png; do
  [[ -f "$arquivo" ]] || erro "arquivo obrigatório ausente: $arquivo"
done

if [[ "${BIBLIA_SKIP_BUILD:-0}" != "1" ]]; then
  log "Compilando em modo release (cargo build --release)"
  cargo build --release
else
  log "BIBLIA_SKIP_BUILD=1: reutilizando binário release existente"
fi
[[ -x target/release/biblia-sagrada ]] || erro "binário não encontrado: target/release/biblia-sagrada"

# ---------------------------------------------------------------------------
# AppDir: layout Freedesktop.org esperado pelo appimagetool.
# ---------------------------------------------------------------------------
rm -rf "$APPDIR"
mkdir -p "$APPDIR/usr/bin" \
         "$APPDIR/usr/share/applications" \
         "$APPDIR/usr/share/icons/hicolor/256x256/apps"

install -m 0755 target/release/biblia-sagrada "$APPDIR/usr/bin/biblia-sagrada"
install -m 0644 assets/icon-256.png \
  "$APPDIR/usr/share/icons/hicolor/256x256/apps/biblia-sagrada.png"

# O Exec do .desktop instalado é absoluto (/usr/bin/...). Dentro do AppImage
# ele precisa ser relativo ao AppDir; as demais chaves são preservadas.
sed 's|^Exec=.*|Exec=biblia-sagrada|' assets/biblia-sagrada.desktop \
  > "$APPDIR/usr/share/applications/biblia-sagrada.desktop"
# O appimagetool procura o .desktop também na raiz do AppDir.
cp "$APPDIR/usr/share/applications/biblia-sagrada.desktop" \
  "$APPDIR/biblia-sagrada.desktop"
cp assets/icon-256.png "$APPDIR/biblia-sagrada.png"
ln -sf usr/share/icons/hicolor/256x256/apps/biblia-sagrada.png \
  "$APPDIR/.DirIcon"

cat > "$APPDIR/AppRun" <<'APPRUN'
#!/bin/sh
HERE="$(dirname "$(readlink -f "$0")")"
export LD_LIBRARY_PATH="$HERE/usr/lib${LD_LIBRARY_PATH:+:$LD_LIBRARY_PATH}"
exec "$HERE/usr/bin/biblia-sagrada" "$@"
APPRUN
chmod 0755 "$APPDIR/AppRun"

# ---------------------------------------------------------------------------
# appimagetool (x86_64.AppImage da AppImageKit).
# ---------------------------------------------------------------------------
mkdir -p "$FERRAMENTAS"
if [[ ! -x "$APPIMAGETOOL" ]]; then
  log "Baixando appimagetool: $APPIMAGETOOL_URL"
  curl -fL --retry 3 --connect-timeout 20 -o "$APPIMAGETOOL" "$APPIMAGETOOL_URL"
  chmod +x "$APPIMAGETOOL"
fi

# Se faltar FUSE, run_appimage repete com --appimage-extract-and-run, que
# extrai o squashfs em /tmp e executa o runtime sem montar o sistema de arquivos.
log "Gerando $SAIDA"
ARCH=x86_64 run_appimage "$APPIMAGETOOL" "$APPDIR" "$SAIDA" || erro "falha ao executar appimagetool"
chmod +x "$SAIDA"
log "AppImage gerado: $SAIDA ($(du -h "$SAIDA" | cut -f1))"

# ---------------------------------------------------------------------------
# Smoke test opcional: inicia o AppImage em um X virtual e encerra por timeout.
# ---------------------------------------------------------------------------
if [[ "${SMOKE_TEST:-0}" == "1" ]]; then
  command -v timeout >/dev/null || erro "SMOKE_TEST=1 exige o comando timeout"
  if ! command -v xvfb-run >/dev/null; then
    log "xvfb-run ausente: smoke test de execução ignorado"
  else
    log "Smoke test: iniciando o AppImage sob Xvfb (15 s)"
    set +e
    timeout 15 xvfb-run -a "$SAIDA" >target/appimage/smoke-test.log 2>&1
    codigo=$?
    set -e
    if [[ $codigo -ne 0 && $codigo -ne 124 ]] \
      && grep -qiE 'libfuse|fuse to run|require fuse|dlopen' target/appimage/smoke-test.log; then
      log "FUSE indisponível: repetindo smoke test com APPIMAGE_EXTRACT_AND_RUN=1"
      set +e
      APPIMAGE_EXTRACT_AND_RUN=1 timeout 15 xvfb-run -a "$SAIDA" \
        >target/appimage/smoke-test.log 2>&1
      codigo=$?
      set -e
    fi
    if [[ $codigo -eq 0 || $codigo -eq 124 ]]; then
      log "Smoke test OK (exit $codigo; 124 = encerrado pelo timeout, esperado)"
    else
      erro "smoke test falhou (exit $codigo); veja target/appimage/smoke-test.log"
    fi
  fi
fi

log "Concluído. Nenhuma release/tag foi criada."
