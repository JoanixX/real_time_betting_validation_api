FROM rust:1.100.1-bookworm AS builder
WORKDIR /app
COPY Cargo.toml Cargo.lock ./
COPY src src
COPY migrations migrations
RUN --mount=type=cache,target=/usr/local/cargo/registry cargo build --locked --release

# Minimal runtime image
FROM debian:bookworm-slim AS runtime
WORKDIR /app

# Root certificates for outbound HTTPS requests
RUN apt-get update && apt-get install -y --no-install-recommends \
    ca-certificates \
    && rm -rf /var/lib/apt/lists/*

# Run without root privileges
RUN groupadd --system appgroup && useradd --system --gid appgroup appuser

# Include runtime configuration and migrations
COPY --from=builder /app/target/release/betting_validation_api betting_validation_api
COPY configuration configuration
COPY migrations migrations

# Grant the application user access to its working directory
RUN chown -R appuser:appgroup /app
USER appuser

EXPOSE 8000

ENV APP_ENVIRONMENT=production

CMD ["./betting_validation_api"]