# Bíblia Sagrada — build Rust (sem Node.js/Electron)
FROM rust:1.100-bookworm AS builder

RUN apt-get update && apt-get install -y --no-install-recommends \
    pkg-config libssl-dev libx11-dev libxkbcommon-dev libwayland-dev \
    libxrandr-dev libxi-dev libgl1-mesa-dev libudev-dev libasound2-dev \
    libfontconfig1-dev && rm -rf /var/lib/apt/lists/*

WORKDIR /app
# Cacheia a compilação das dependências: esta camada só muda quando o lock muda.
COPY Cargo.toml Cargo.lock ./
RUN mkdir -p src && echo 'fn main() {}' > src/main.rs \
    && cargo build --release --locked \
    && rm -rf src

COPY . .
RUN cargo build --release --locked

FROM debian:bookworm-slim
RUN apt-get update && apt-get install -y --no-install-recommends \
    ca-certificates libx11-6 libxkbcommon0 libxkbcommon-x11-0 \
    libwayland-client0 libxrandr2 libxi6 libgl1 libasound2 \
    libfontconfig1 libgtk-3-0 && rm -rf /var/lib/apt/lists/*

COPY --from=builder /app/target/release/biblia-sagrada /usr/local/bin/biblia-sagrada
COPY --from=builder /app/assets/icon-256.png /usr/share/icons/hicolor/256x256/apps/biblia-sagrada.png

ENTRYPOINT ["/usr/local/bin/biblia-sagrada"]
