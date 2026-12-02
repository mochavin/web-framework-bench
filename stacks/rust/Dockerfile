# One image per Rust framework:
#   docker build --build-arg FRAMEWORK=axum .
# Supported: axum, actix, rocket, loco, laravel
FROM rust:1-slim-bookworm AS build
ARG FRAMEWORK
WORKDIR /src

RUN apt-get update && apt-get install -y --no-install-recommends pkg-config libssl-dev \
    && rm -rf /var/lib/apt/lists/*

COPY Cargo.toml ./
COPY common ./common
COPY crates ./crates

RUN cargo build --release --bin "${FRAMEWORK}-bench" \
    && cp "/src/target/release/${FRAMEWORK}-bench" /server

FROM debian:bookworm-slim
ARG FRAMEWORK
RUN apt-get update && apt-get install -y --no-install-recommends ca-certificates libssl3 \
    && rm -rf /var/lib/apt/lists/*
WORKDIR /app
COPY --from=build /server /app/server
# Copy Loco config directory when building the loco image (harmless if unused).
COPY crates/loco-bench/config /app/config
EXPOSE 8000
ENTRYPOINT ["/app/server"]
