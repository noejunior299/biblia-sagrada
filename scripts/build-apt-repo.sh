#!/usr/bin/env bash
# Gera repositório APT assinado (Caminho 1) para GitHub Pages / domínio próprio.
#
# Uso:
#   export PATH="$HOME/.cargo/bin:$PATH"
#   cargo deb                                  # gera target/debian/*.deb
#   bash scripts/build-apt-repo.sh apt         # saída em ./apt
#
# Assinatura opcional:
#   APT_GPG_PRIVATE_KEY="$(cat key.asc)" APT_GPG_KEYID=SEU_KEYID bash scripts/build-apt-repo.sh apt
#
# Se APT_GPG_KEYID não for informado, gera repo sem assinatura (não recomendado).
set -euo pipefail

OUT="${1:-apt}"
DEB="${2:-}"
SUITE="${APT_SUITE:-stable}"
COMPONENT="${APT_COMPONENT:-main}"
ARCH="${APT_ARCH:-amd64}"
PKG="biblia-sagrada"

if [[ -z "$DEB" ]]; then
    # último .deb gerado
    DEB=$(ls -t target/debian/${PKG}_*_${ARCH}.deb target/debian/${PKG}_*-*.deb 2>/dev/null | head -n1 || true)
fi
if [[ -z "$DEB" || ! -f "$DEB" ]]; then
    echo "erro: .deb não encontrado; rode 'cargo deb' antes ou passe caminho como 2º arg" >&2
    exit 1
fi

POOL="$OUT/pool/main/b/$PKG"
DISTS="$OUT/dists/$SUITE/$COMPONENT/binary-$ARCH"
mkdir -p "$POOL" "$DISTS"

# limpa metadados antigos mas preserva pool de outros arquivos
rm -f "$DISTS/Packages" "$DISTS/Packages.gz" "$OUT/dists/$SUITE/Release" "$OUT/dists/$SUITE/InRelease"

cp "$DEB" "$POOL/"

# #186: publicar só a versão atual. Remove do pool qualquer .deb cuja
# versão (do nome do arquivo) difira da do pacote publicado — limpeza
# documentada em docs/release.md §8 — e a verificação pós-geração abaixo
# reprova se ainda restar versão divergente.
versao_do_arquivo() {
    local base
    base="$(basename "$1")"
    base="${base#${PKG}_}"
    echo "${base%%_*}"
}
VERSAO_DEB="$(versao_do_arquivo "$DEB")"
for antigo in "$POOL"/${PKG}_*.deb; do
    [[ -e "$antigo" ]] || continue
    if [[ "$(versao_do_arquivo "$antigo")" != "$VERSAO_DEB" ]]; then
        echo "removendo do pool (versão divergente da atual ${VERSAO_DEB}): $antigo"
        rm -f "$antigo"
    fi
done

# Packages relativo à raiz do repo APT ($OUT)
( cd "$OUT" && apt-ftparchive packages pool ) > "$DISTS/Packages"
gzip -nf9 -c "$DISTS/Packages" > "$DISTS/Packages.gz"

# #186: verificação pós-publicação obrigatória — o `Version:` do Packages
# gerado precisa ser o do .deb publicado, e nenhum .deb do pool pode
# divergir dele (senão o pool e o Packages publicados se contradizem).
VERSAO_PACKAGES="$(awk '/^Version:/{print $2; exit}' "$DISTS/Packages")"
if [[ -z "$VERSAO_PACKAGES" || "$VERSAO_PACKAGES" != "$VERSAO_DEB" ]]; then
    echo "ERRO: Version: do Packages (${VERSAO_PACKAGES:-vazio}) != versão do .deb (${VERSAO_DEB})" >&2
    exit 1
fi
for deb_pool in "$POOL"/${PKG}_*.deb; do
    [[ -e "$deb_pool" ]] || continue
    if [[ "$(versao_do_arquivo "$deb_pool")" != "$VERSAO_PACKAGES" ]]; then
        echo "ERRO: pool diverge do Packages: $deb_pool (esperado ${VERSAO_PACKAGES})" >&2
        exit 1
    fi
done
echo "OK: pool e Packages somente na versão ${VERSAO_PACKAGES} (#186)"

# Release (não incluir Release próprio nos checksums)
REL="$OUT/dists/$SUITE/Release"
rm -f "$REL"
REL_BODY=$(mktemp)
( cd "$OUT" && apt-ftparchive release "dists/$SUITE" ) > "$REL_BODY" || true
{
    echo "Origin: Bíblia Sagrada"
    echo "Label: Bíblia Sagrada"
    echo "Suite: $SUITE"
    echo "Codename: $SUITE"
    echo "Architectures: $ARCH"
    echo "Components: $COMPONENT"
    echo "Description: Repositório APT do app Bíblia Sagrada"
    cat "$REL_BODY"
} > "$REL"
rm -f "$REL_BODY"

KEYID="${APT_GPG_KEYID:-}"
if [[ -n "${APT_GPG_PRIVATE_KEY:-}" ]]; then
    GNUPGHOME_TMP=$(mktemp -d)
    export GNUPGHOME="$GNUPGHOME_TMP"
    trap 'rm -rf "$GNUPGHOME_TMP"' EXIT
    printf '%s' "$APT_GPG_PRIVATE_KEY" | gpg --batch --import
    if [[ -z "$KEYID" ]]; then
        KEYID=$(gpg --batch --list-secret-keys --with-colons | awk -F: '/^sec/{print $5; exit}')
    fi
    gpg --batch --yes --export "$KEYID" > "$OUT/${PKG}.gpg"
fi

if [[ -n "$KEYID" ]]; then
    gpg --batch --yes --default-key "$KEYID" --clearsign \
        -o "$OUT/dists/$SUITE/InRelease" "$OUT/dists/$SUITE/Release"
    echo "Repo assinado: $OUT/dists/$SUITE/InRelease"
    echo "Chave pública: $OUT/${PKG}.gpg"
else
    echo "AVISO: repo sem assinatura; usuários precisariam 'trusted=yes'. Prefira APT_GPG_KEYID." >&2
fi

echo "Repo gerado em: $OUT"
echo "Fonte .deb: $DEB"
