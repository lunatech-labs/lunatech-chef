# Packaging of the Rust service for Clever Cloud (step 4, part "switch", ADR-003 and the decision of
# 2026-12-17: a NEW Clever Cloud application of type Docker takes the domain at cut-over, the legacy
# application stays untouched and stopped). STAGING FIRST: nothing here has run on Clever Cloud yet.
#
# Build context: the repository root (Clever Cloud clones the whole repository). Set on the Clever
# Cloud application:  CC_DOCKERFILE=chef-rs/Dockerfile
# The frontend's three settings are build-time (Vite reads REACT_APP_* from the environment): set
# them as environment variables of the application, Clever Cloud passes them as build arguments.
#
# The service listens on 0.0.0.0:$PORT (default 8080) and serves the built frontend from
# ./frontend/build, relative to its working directory.

# ---- 1. the frontend (the legacy builds it with Vite as well: `npm run build`, output `build/`)
FROM node:24-alpine AS frontend
WORKDIR /src/frontend
COPY frontend/package.json frontend/package-lock.json ./
RUN npm ci
COPY frontend ./
ARG REACT_APP_BASE_URL
ARG REACT_APP_REALMS_URL
ARG REACT_APP_CLIENT_ID
ENV REACT_APP_BASE_URL=$REACT_APP_BASE_URL \
    REACT_APP_REALMS_URL=$REACT_APP_REALMS_URL \
    REACT_APP_CLIENT_ID=$REACT_APP_CLIENT_ID
RUN npm run build

# ---- 2. the service (the toolchain is the one the workspace pins: chef-rs/rust-toolchain.toml)
FROM rust:1.100.1-slim-bookworm AS service
# aws-lc-rs (the one crypto provider, ADR-002) builds C code
RUN apt-get update && apt-get install -y --no-install-recommends build-essential cmake clang && rm -rf /var/lib/apt/lists/*
WORKDIR /src
COPY chef-rs ./chef-rs
# the golden data is only needed by the tests, not by the binary
RUN cd chef-rs && cargo build --release --locked -p chef --bin chef

# ---- 3. the image that runs
FROM debian:bookworm-slim
# CA certificates: reqwest (Slack) and lettre (mail) verify servers against the system roots
RUN apt-get update && apt-get install -y --no-install-recommends ca-certificates && rm -rf /var/lib/apt/lists/* \
    && useradd --system --no-create-home --uid 10001 chef
WORKDIR /app
COPY --from=service /src/chef-rs/target/release/chef /app/chef
COPY --from=frontend /src/frontend/build /app/frontend/build
USER chef
ENV PORT=8080
EXPOSE 8080
CMD ["/app/chef"]
