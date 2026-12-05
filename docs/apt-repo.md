# Repositório APT no GitHub Pages

Sem domínio custom. Base usada:

```text
https://noejunior299.github.io/biblia-sagrada/apt
```

GitHub Pages está publicando a raiz do repo `main`; o repositório APT fica em `/apt`.

## Usuário

```bash
sudo install -d -m 0755 /usr/share/keyrings

sudo curl -fsSL https://noejunior299.github.io/biblia-sagrada/apt/biblia-sagrada.gpg \
  -o /usr/share/keyrings/biblia-sagrada.gpg

echo "deb [signed-by=/usr/share/keyrings/biblia-sagrada.gpg] https://noejunior299.github.io/biblia-sagrada/apt stable main" \
  | sudo tee /etc/apt/sources.list.d/biblia-sagrada.list

sudo apt update
sudo apt install biblia-sagrada
```

Atualizar:

```bash
sudo apt update && sudo apt upgrade
```

Remover repo:

```bash
sudo rm /etc/apt/sources.list.d/biblia-sagrada.list
sudo apt update
```

## Publicação / atualização

```bash
export PATH="$HOME/.cargo/bin:$PATH"
cargo deb
bash scripts/build-apt-repo.sh apt
```

Commitar `apt/`. Sem domínio custom, **não criar `CNAME`**.

### Assinatura GPG

`scripts/build-apt-repo.sh` gera `apt/dists/stable/InRelease` e `apt/biblia-sagrada.gpg`.

- Chave pública binária em `apt/biblia-sagrada.gpg`.
- Chave privada **não** é commitada.
- Keyid atual: `C81CFCDB8F98C42D`.
- Secret sugerido: `APT_GPG_PRIVATE_KEY` com `gpg --armor --export-secret-keys KEYID`; usar `APT_GPG_KEYID=C81CFCDB8F98C42D`.

```bash
APT_GPG_PRIVATE_KEY="$(cat key.asc)" APT_GPG_KEYID=C81CFCDB8F98C42D \
  bash scripts/build-apt-repo.sh apt
```

## Estrutura

```text
apt/
  biblia-sagrada.gpg
  dists/stable/Release
  dists/stable/InRelease
  dists/stable/main/binary-amd64/Packages
  dists/stable/main/binary-amd64/Packages.gz
  pool/main/b/biblia-sagrada/*.deb
```
