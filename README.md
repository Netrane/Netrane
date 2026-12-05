# Netrane

Independent Rust network toolkit for Windows, Linux, macOS and Linux containers.

**Development preview:** the current build provides a shared capability model, persistent typed settings, generic module lifecycle, bounded local event history and CLI. No proxy, packet interception, driver, DNS server or GUI is implemented yet.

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

The standard backend remains the default and will continue to be supported when native backends are introduced. Auto prefers a verified standard backend; an explicit choice is never silently replaced. Driverless mode disables selection. The settings command previews requested configuration; it does not load drivers or alter networking. Use the config command to persist settings. Both real backend implementations remain unavailable. Runtime cleanup is currently tested with mock modules only.

## Configuration

```sh
netrane config init netrane.toml
netrane config set-backend netrane.toml native
netrane config set-driverless netrane.toml true
netrane config set-rollback netrane.toml true
netrane config show netrane.toml
netrane config validate netrane.toml
```

Schema 1 uses a strict scalar TOML subset (four required keys, blank lines and full-line comments). Unknown, duplicate and unsupported fields fail validation. Initialization never overwrites an existing file; replacement uses a synchronized temporary file in the same directory. Use a local filesystem supporting hard links and serialize writers. Settings changes do not activate any driver. Runtime keeps a bounded in-memory history of lifecycle events; it does not store traffic.

## Container

```sh
docker build -t netrane:dev .
docker run --rm netrane:dev capabilities
```

The container runs as an unprivileged user and does not change host networking.

## Platforms

Windows, Linux, macOS and Docker are developed in parallel. Capability reports describe this build, not planned support. Licensing is pending dependency and upstream review; no third-party source has been imported.
