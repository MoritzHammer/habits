# Mehrstufig: ein einzelnes Rust-Binary (mit eingebettetem Frontend) in schlankem, unprivilegiertem Image.
FROM rust:1-bookworm AS builder
WORKDIR /app
ARG CARGO_BUILD_JOBS=2
ENV CARGO_BUILD_JOBS=${CARGO_BUILD_JOBS}
COPY Cargo.toml Cargo.lock* ./
COPY kit ./kit
RUN mkdir -p src && echo 'fn main() {}' > src/main.rs && mkdir -p web migrations \
    && cargo build --release --locked && rm -rf src
COPY migrations ./migrations
COPY web ./web
COPY src ./src
RUN touch src/main.rs && cargo build --release --locked

FROM debian:bookworm-slim AS runtime
RUN apt-get update \
    && apt-get install -y --no-install-recommends ca-certificates curl tzdata \
    && rm -rf /var/lib/apt/lists/* \
    && useradd --system --uid 1000 --create-home --shell /usr/sbin/nologin habits \
    && mkdir -p /data && chown -R habits:habits /data
COPY --from=builder /app/target/release/habits /usr/local/bin/habits
USER habits
WORKDIR /data
VOLUME ["/data"]
EXPOSE 8080
ENV BIND_ADDR=0.0.0.0:8080 DATA_DIR=/data AUTH_MODE=authelia RUST_LOG=habits=info,tower_http=info
HEALTHCHECK --interval=30s --timeout=5s --start-period=10s --retries=3 \
    CMD curl -fsS http://127.0.0.1:8080/api/health >/dev/null || exit 1
ENTRYPOINT ["/usr/local/bin/habits"]
