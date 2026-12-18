# syntax=docker/dockerfile:1

# ---- Frontend build -----------------------------------------------------------
FROM node:24-bookworm-slim AS frontend-build
WORKDIR /build/frontend
RUN npm install --global pnpm@12.21.0
COPY frontend/package.json frontend/pnpm-lock.yaml ./
RUN pnpm install --frozen-lockfile
COPY frontend/ ./
RUN pnpm build

# ---- Backend build ------------------------------------------------------------
FROM rust:1.100-slim-bookworm AS backend-build
RUN apt-get update \
    && apt-get install -y --no-install-recommends build-essential pkg-config \
    && rm -rf /var/lib/apt/lists/*
WORKDIR /build

# Compile third-party crates first so source-only changes reuse this layer.
COPY backend/Cargo.toml backend/Cargo.lock ./
RUN mkdir src \
    && printf 'fn main() {}\n' > src/main.rs \
    && cargo build --release --locked \
    && rm -rf src

COPY backend/ ./
RUN touch src/main.rs src/lib.rs \
    && cargo build --release --locked

# ---- Runtime ------------------------------------------------------------------
FROM debian:bookworm-slim AS runtime
RUN apt-get update \
    && apt-get install -y --no-install-recommends ca-certificates curl \
    && rm -rf /var/lib/apt/lists/* \
    && groupadd --system --gid 10001 app \
    && useradd --system --uid 10001 --gid app --home-dir /app --no-create-home --shell /usr/sbin/nologin app

WORKDIR /app
COPY --from=backend-build /build/target/release/emote-analyzer /usr/local/bin/emote-analyzer
COPY --from=frontend-build /build/frontend/dist ./frontend/dist
RUN mkdir -p /app/data && chown -R app:app /app

USER app

ENV BIND_ADDR=0.0.0.0:3000 \
    FRONTEND_DIR=/app/frontend/dist \
    DATABASE_URL=sqlite://data/analyzer.sqlite3 \
    APP_BASE_URL=http://localhost:3000 \
    RUST_LOG=info

EXPOSE 3000
VOLUME ["/app/data"]

HEALTHCHECK --interval=30s --timeout=5s --start-period=10s --retries=3 \
    CMD curl -fsS http://127.0.0.1:3000/api/health || exit 1

ENTRYPOINT ["emote-analyzer"]
