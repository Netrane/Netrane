# Netrane

Independent Rust network toolkit for Windows, Linux, macOS and Linux containers.

**Development preview:** the current build provides a shared capability model and CLI only. No proxy, packet interception, driver, DNS server or GUI is implemented yet.

## Build and test

```sh
cargo build --workspace
cargo test --workspace
cargo run -p netrane-cli -- capabilities
cargo run -p netrane-cli -- version
```

## Container

```sh
docker build -t netrane:dev .
docker run --rm netrane:dev capabilities
```

The container runs as an unprivileged user and does not change host networking.

## Platforms

Windows, Linux, macOS and Docker are developed in parallel. Capability reports describe this build, not planned support. Licensing is pending dependency and upstream review; no third-party source has been imported.
