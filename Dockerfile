# ==================== Stage 1: Build Web PWA Frontend ====================
FROM node:22-alpine AS frontend-builder
WORKDIR /build/frontend
COPY frontend/package.json frontend/package-lock.json ./
RUN npm ci
COPY frontend/ ./
RUN npm run build

# ==================== Stage 2: Build Rust Backend (Release Mini) ====================
FROM rust:slim-bookworm AS backend-builder
WORKDIR /build
RUN apt-get update && apt-get install -y --no-install-recommends pkg-config ca-certificates && rm -rf /var/lib/apt/lists/*
COPY Cargo.toml Cargo.lock ./
COPY backend/ ./backend/
RUN cargo build --release --package wowok-backend

# ==================== Stage 3: Ultra-Lightweight Production Runtime ====================
FROM node:22-bookworm-slim AS runtime
WORKDIR /app

RUN apt-get update && apt-get install -y --no-install-recommends ca-certificates && rm -rf /var/lib/apt/lists/*

# Install hanya dependensi produksi WA Bridge (Baileys)
COPY wa-bridge/package.json wa-bridge/package-lock.json ./wa-bridge/
RUN cd /app/wa-bridge && npm ci --omit=dev
COPY wa-bridge/index.mjs ./wa-bridge/index.mjs

# Salin hasil build Rust + Frontend PWA
COPY --from=backend-builder /build/target/release/wowok-backend /app/wowok-backend
COPY --from=frontend-builder /build/frontend/dist /app/frontend/dist

# Entrypoint untuk menjalankan WA Bridge + Rust Core Server sekaligus
COPY docker-entrypoint.sh /app/docker-entrypoint.sh
RUN chmod +x /app/docker-entrypoint.sh && mkdir -p /data/auth_session

ENV HOST=0.0.0.0
ENV PORT=8080
ENV DATABASE_URL=sqlite:///data/wowok.db?mode=rwc
ENV DEV_EXPOSE_OTP=false
ENV WA_BRIDGE_HOST=0.0.0.0
ENV WA_BRIDGE_PORT=3001
ENV WA_BRIDGE_URL=http://127.0.0.1:3001
ENV WA_AUTH_DIR=/data/auth_session

VOLUME ["/data"]
EXPOSE 8080 3001

CMD ["/app/docker-entrypoint.sh"]
