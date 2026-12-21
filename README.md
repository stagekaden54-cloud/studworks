# Studworks

Clean-room **Studworks** game engine (Rust).

Not affiliated with Roblox. This repository holds original Studworks code — networking, physics, rendering, desktop client, and server — not a port of any third-party client source tree.

## Repository layout

| Folder | Responsibility |
|---|---|
| `desktop-client/` | Desktop application entry point, CLI, and client-side joining |
| `rendering/` | wgpu renderer, meshes, HUD, shaders, and window loop |
| `networking/protocol/` | Session protocol, messages, and in-process authority |
| `networking/transport/` | QUIC transport and TLS configuration |
| `engine-core/` | World, parts, and transforms |
| `physics/` | Rapier3D physics |
| `player-system/` | Player identity and character lifecycle |
| `game-server/` | Authoritative game server |

Each folder containing a Rust component has its own Cargo package. The root `Cargo.toml` ties them together as one workspace.

## Build and test

```bash
cargo test --workspace --all-targets
cargo clippy --workspace --all-targets -- -D warnings
cargo run -p studworks-desktop-client -- --headless
```

Launch the desktop client with no arguments for the windowed renderer:

```bash
cargo run -p studworks-desktop-client
```

## Secure LAN server setup

The network server intentionally refuses to start without explicit TLS certificate/key files and a private join credential. See [SECURITY.md](SECURITY.md) for certificate generation and environment configuration.

The server uses a shared private-server join token as an interim access gate. It is **not** a user-account system; production accounts, short-lived signed session tickets, revocation, and per-user authorization are still future work.

After setting the required environment variables in the server and client environments:

```bash
cargo run -p studworks-game-server -- 0.0.0.0:7777
cargo run -p studworks-desktop-client -- --join 127.0.0.1:7777 Player
```

Player IDs are assigned by the server for each connection; clients cannot choose another player's ID.

## Related

- Product / platform blueprint: [studworks-platform](https://github.com/stagekaden54-cloud/studworks-platform)

## License

All rights reserved for now unless a LICENSE file is added later.
