# Netrane

Independent Rust network toolkit for Windows, Linux, macOS and Linux containers.

**Development preview:** the current build provides a shared capability model, typed settings, generic module lifecycle and CLI. No proxy, packet interception, driver, DNS server or GUI is implemented yet.

## Build and test

```sh
cargo build --workspace
cargo test --workspace
cargo run -p netrane-cli -- capabilities
cargo run -p netrane-cli -- version
cargo run -p netrane-cli -- settings standard
cargo run -p netrane-cli -- settings native --driverless
```

## Backend preference

The standard backend remains the default and will continue to be supported when native backends are introduced. Auto prefers a verified standard backend; an explicit choice is never silently replaced. Driverless mode disables selection. The settings command previews the requested configuration; it does not persist settings, load drivers or alter networking. Both real backend implementations remain unavailable. Runtime cleanup is currently tested with mock modules only.

## Container

```sh
docker build -t netrane:dev .
docker run --rm netrane:dev capabilities
```

The container runs as an unprivileged user and does not change host networking.

## Platforms

Windows, Linux, macOS and Docker are developed in parallel. Capability reports describe this build, not planned support. Licensing is pending dependency and upstream review; no third-party source has been imported.
