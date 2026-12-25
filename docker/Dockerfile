# syntax=docker/dockerfile:1
# Slim headless CPU image for Export² CLI, batch workers, MCP, and `export2 serve`.

FROM rust:1.88-slim-bookworm AS builder
WORKDIR /src
COPY Cargo.toml Cargo.lock ./
COPY crates ./crates
RUN cargo build --release -p export2-cli \
    && strip target/release/export2

FROM debian:bookworm-slim AS runtime
RUN apt-get update \
    && apt-get install -y --no-install-recommends ffmpeg curl ca-certificates \
    && rm -rf /var/lib/apt/lists/* \
    && useradd -m -u 10001 export2

COPY --from=builder /src/target/release/export2 /usr/local/bin/export2
RUN mkdir -p /data/jobs && chown -R export2:export2 /data

USER export2
WORKDIR /data
EXPOSE 8080

HEALTHCHECK --interval=30s --timeout=5s --start-period=5s --retries=3 \
    CMD curl -fsS http://127.0.0.1:8080/health || exit 1

ENTRYPOINT ["export2"]
CMD ["serve", "--host", "0.0.0.0", "--port", "8080", "--workers", "2", "--output-dir", "/data/jobs"]
