FROM rust:1.85-bookworm AS build
WORKDIR /src
COPY Cargo.toml Cargo.lock ./
COPY crates ./crates
RUN cargo build --locked --release -p netrane-cli

FROM debian:bookworm-slim
COPY --from=build /src/target/release/netrane /usr/local/bin/netrane
USER 65532:65532
ENTRYPOINT ["/usr/local/bin/netrane"]
CMD ["capabilities"]
