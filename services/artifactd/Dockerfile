# rust:1.100-slim, pinado por digest (2026-12-06)
FROM rust:1.100-slim@sha256:391b75c3f92c9be38199a8c5b93a4e05394f1b33e288aac99f327706f918a578 AS build
WORKDIR /src
COPY Cargo.toml ./
COPY src ./src
RUN cargo build --release

# debian:stable-slim, pinado por digest (2026-12-06)
FROM debian:stable-slim@sha256:a64d9dbf633e2a2503afac76be521dc25d9b5765150b30d31a3914d4ae969cab
RUN apt-get update \
    && apt-get install -y --no-install-recommends ca-certificates \
    && rm -rf /var/lib/apt/lists/*
COPY --from=build /src/target/release/artifactd /usr/local/bin/artifactd
EXPOSE 8090
CMD ["artifactd"]
