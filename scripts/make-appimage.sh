#!/usr/bin/env bash
# Gera o AppImage x86_64 da Bíblia Sagrada (issue #29).
#
# Uso: scripts/make-appimage.sh
#
# Saída: target/appimage/Bíblia Sagrada-<VERSAO>-x86_64.AppImage
# (o nome do arquivo segue o `Name=` do desktop, como o teste do catálogo
# AppImageHub exige; ver https://github.com/AppImage/appimage.github.io#13769)
#
# Variáveis de ambiente:
#   VERSAO                 versão do artefato (padrão: VERSION ou versão de
#                          Cargo.toml, via scripts/version.sh; issue #52)
#   VERSION                alternativa a VERSAO (usada pelo CI: env.VERSION)
#   APPIMAGETOOL_URL       URL do appimagetool (padrão: release "continuous")
#   APPIMAGETOOL            caminho de um appimagetool já baixado
#   SMOKE_TEST=1           após gerar, tenta iniciar o AppImage sob Xvfb
#   BIBLIA_SKIP_BUILD=1    reutiliza target/release/biblia-sagrada (diagnóstico)
#   BIBLIA_APPIMAGE_ALLOW_NEW_GLIBC=1
#                          permite gerar num host com glibc > 2.35 (só para
#                          diagnóstico local; o artefato de release NÃO sai
#                          assim — o CI builda em ubuntu:22.04, glibc 2.35)
#
# Se o FUSE não estiver disponível, o script usa --appimage-extract-and-run
# tanto para o appimagetool quanto para o smoke test.
#
# Compatibilidade: o AppImage empacota as bibliotecas dinâmicas do binário
# (DT_NEEDED resolvidos via ldd, mais as carregadas via dlopen como
# libxkbcommon-x11, que o winit busca só em runtime) — exceto o núcleo do
# glibc (libc/ld-linux & cia., fornecido pelo sistema) e a pilha GL/Vulkan
# (libGL/libEGL/libvulkan e driver: o AppImage não pode assumir o driver
# gráfico do host). Como o binário e as libs vêm da base de build, o CI
# builda em ubuntu:22.04: glibc máximo 2.35, que roda em qualquer Ubuntu
# LTS ainda suportado (o teste do catálogo roda no LTS mais antigo).
set -euo pipefail

cd "$(dirname "${BASH_SOURCE[0]}")/.."

# Versão do artefato (issue #52): sem hardcode; VERSAO > VERSION > Cargo.toml.
if [[ -z "${VERSAO:-}" ]]; then
  VERSAO="${VERSION:-$(scripts/version.sh)}"
fi
ARQUIVO="Bíblia Sagrada-${VERSAO}-x86_64.AppImage"
APPDIR="target/appimage/AppDir"
SAIDA="target/appimage/${ARQUIVO}"
FERRAMENTAS="target/appimage/tools"
APPIMAGETOOL_URL="${APPIMAGETOOL_URL:-https://github.com/AppImage/AppImageKit/releases/download/continuous/appimagetool-x86_64.AppImage}"
APPIMAGETOOL="${APPIMAGETOOL:-$FERRAMENTAS/appimagetool-x86_64.AppImage}"
# Info de atualização embutida (AppImageUpdate/zsync): aponta para o .zsync
# da última release no GitHub. O padrão usa o nome COMO O GITHUB PUBLICA o
# asset (ele troca espaço por ponto e remove acento): Biblia.Sagrada-....
APPIMAGE_UPDATE_INFO="${APPIMAGE_UPDATE_INFO:-gh-releases-zsync|noejunior299|biblia-sagrada|latest|Biblia.Sagrada-*-x86_64.AppImage.zsync}"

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

# ---------------------------------------------------------------------------
# Bibliotecas empacotadas (AppImageHub #13769: libxkbcommon-x11 ausente).
# Copia as DT_NEEDED (ldd transitivo) + as dlopen conhecidas do winit/egui,
# exceto núcleo do glibc (sistema) e pilha GL/Vulkan (driver do host).
# ---------------------------------------------------------------------------
mkdir -p "$APPDIR/usr/lib"
LIBS_EXCLUIDAS=" ld-linux-x86-64.so.2 libc.so.6 libm.so.6 libpthread.so.0 \
  libdl.so.2 librt.so.1 libutil.so.1 "
empacotar_lib() {
  local caminho="$1" base real
  [[ -n "$caminho" && -e "$caminho" ]] || return 0
  base="$(basename "$caminho")"
  case "$LIBS_EXCLUIDAS" in *" $base "*) return 0 ;; esac
  case "$base" in
    libGL.so*|libEGL.so*|libGLX.so*|libGLdispatch.so*|libglapi.so*|libgbm.so*|libOpenGL.so*|libGLESv*.so*|libvulkan.so*|libdrm.so*)
      log "lib do host (driver gráfico): $base (não empacotada)"
      return 0 ;;
  esac
  [[ -e "$APPDIR/usr/lib/$base" ]] && return 0
  real="$(readlink -f "$caminho")"
  install -m 0644 "$real" "$APPDIR/usr/lib/$base"
  log "empacotada: $base"
}
empacotar_de_ldd() {
  # $1 = binário/biblioteca; linhas "libfoo.so.1 => /caminho (0x...)"
  ldd "$1" 2>/dev/null | awk '/=> \// {print $3} /^\// {print $1}' | while read -r caminho; do
    empacotar_lib "$caminho"
  done || true
}
empacotar_por_soname() {
  local soname caminho
  for soname in "$@"; do
    # sem `exit` no awk: fechar o pipe cedo faria o ldconfig morrer com
    # SIGPIPE e, com `pipefail`, abortaria o script (exit 141)
    caminho="$(ldconfig -p 2>/dev/null | awk -v s="$soname" '$1 == s && !visto {print $NF; visto = 1}')"
    if [[ -n "$caminho" ]]; then
      empacotar_lib "$caminho"
      empacotar_de_ldd "$caminho"
    else
      log "aviso: biblioteca dlopen não encontrada na base de build: $soname"
    fi
  done
}
empacotar_de_ldd "$APPDIR/usr/bin/biblia-sagrada"
# dlopen em runtime (winit/X11 e afins não aparecem no DT_NEEDED).
empacotar_por_soname libxkbcommon-x11.so.0 libXcursor.so.1 libXrandr.so.2 \
  libXi.so.6 libXinerama.so.1 libwayland-client.so.0 libwayland-cursor.so.0 \
  libxcb.so.1 libasound.so.2

# Glibc máxima referenciada (binário + libs empacotadas): teto 2.35
# (ubuntu:22.04). Acima disso o catálogo reprova no LTS mais antigo.
GLIBC_MAX="$( { objdump -T "$APPDIR/usr/bin/biblia-sagrada" "$APPDIR"/usr/lib/*.so* 2>/dev/null || true; } \
  | grep -oE 'GLIBC_[0-9]+\.[0-9]+' | sed 's/^GLIBC_//' | sort -V | tail -n1 || true )"
log "glibc máxima referenciada: ${GLIBC_MAX:-não detectada}"
if [[ -n "$GLIBC_MAX" ]] && [[ "$(printf '2.35\n%s\n' "$GLIBC_MAX" | sort -V | tail -n1)" != "2.35" ]]; then
  if [[ "${BIBLIA_APPIMAGE_ALLOW_NEW_GLIBC:-0}" == "1" ]]; then
    log "AVISO: glibc $GLIBC_MAX > 2.35 — artefato só para diagnóstico local"
  else
    erro "glibc $GLIBC_MAX > 2.35: build o AppImage na base mais antiga (o CI usa ubuntu:22.04) ou use BIBLIA_APPIMAGE_ALLOW_NEW_GLIBC=1 só para diagnóstico"
  fi
fi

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
# -u: embute a info de atualização e gera o .zsync ao lado do AppImage
# (publicado na mesma release; AppImageUpdate usa os dois).
ARCH=x86_64 run_appimage "$APPIMAGETOOL" -u "$APPIMAGE_UPDATE_INFO" "$APPDIR" "$SAIDA" \
  || erro "falha ao executar appimagetool"
chmod +x "$SAIDA"
# O appimagetool grava o .zsync no diretório atual (basename da saída);
# move para junto do AppImage, que é o que o CI publica.
if [[ ! -f "$SAIDA.zsync" && -f "$(basename "$SAIDA").zsync" ]]; then
  mv "$(basename "$SAIDA").zsync" "$SAIDA.zsync"
fi
[[ -f "$SAIDA.zsync" ]] || erro "appimagetool não gerou $SAIDA.zsync (update info)"
log "AppImage gerado: $SAIDA ($(du -h "$SAIDA" | cut -f1)) + .zsync"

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
