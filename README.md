# Netrane

Independent Rust network toolkit for Windows, Linux, macOS and Linux containers.

**Development preview:** the current build provides a shared capability model, persistent typed settings, generic module lifecycle, bounded local event history, shared socket primitives and CLI. No proxy, packet interception, driver, DNS server or GUI is implemented yet.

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

Schema 1 uses TOML or JSON (selected by the .json extension; otherwise TOML). Existing four-key TOML settings remain compatible. Unknown, duplicate and unsupported fields fail validation. Initialization never overwrites an existing file; replacement uses a synchronized temporary file in the same directory. Use a local filesystem supporting hard links and serialize writers. Settings changes do not activate any driver. Runtime keeps a bounded in-memory history of lifecycle events; it does not store traffic.

## Network foundation

The core library includes cooperative cancellation, a shared concurrency budget with RAII permits, bounded TCP connection attempts, TCP/UDP socket timeouts and loopback tests. The original synchronous socket manager remains available. The Tokio manager supports cancellable TCP connection and bounded read/write operations; it uses the same shared resource budget. It does not interrupt the synchronous manager's blocking calls. No system networking configuration is modified. Public network engines remain unimplemented.

## Async task supervision

The shared TaskGroup bounds the number of Tokio tasks, collects completion, failure, cancellation and panic counts, requests cooperative shutdown and aborts remaining asynchronous tasks after a configurable grace period. A separate abort deadline reports tasks that have not terminated; blocking work is not guaranteed to stop. The async socket manager records aggregate TCP/UDP opens and successful read/write byte counts, shared by clones. Counters are process-local, not system-wide traffic statistics. No addresses or payloads are collected. IPv6 loopback is tested where supported.

## Container

```sh
docker build -t netrane:dev .
docker run --rm netrane:dev capabilities
```

The container runs as an unprivileged user and does not change host networking.

## Platforms

Windows, Linux, macOS and Docker are developed in parallel. Capability reports describe this build, not planned support. Licensing is pending dependency and upstream review; no third-party source has been imported.
