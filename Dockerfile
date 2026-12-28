FROM rust:bookworm AS builder
WORKDIR /app

COPY Cargo.toml Cargo.lock ./
COPY crates ./crates
COPY examples ./examples

RUN cargo build --release -p meridian-cli --locked

FROM debian:bookworm-slim
RUN apt-get update && apt-get install -y --no-install-recommends curl ca-certificates && rm -rf /var/lib/apt/lists/*
WORKDIR /app

COPY --from=builder /app/target/release/meridian-cli /usr/local/bin/meridian-cli
COPY --from=builder /app/examples /app/examples

ENV PORT=8090
ENV MERIDIAN_ACCOUNT=GABPSEEQMX6GWD75SGPDQR2W4NLNCCSWSBODDIR2JOWH4CGC6FGPBSO6
EXPOSE 8090

CMD ["sh", "-c", "meridian-cli simulation --testnet --account \"${MERIDIAN_ACCOUNT}\" --sync-balances --strategies /app/examples/custom_strategies.json --cycles 0 --interval 5 --serve --bind \"0.0.0.0:${PORT}\""]
