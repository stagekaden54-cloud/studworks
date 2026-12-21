# Studworks

Clean-room **Studworks** game engine (Rust).

Not affiliated with Roblox. This repository holds original Studworks code — networking, physics, client, and server — not a port of any third-party client source tree.

## Workspace

| Crate | Role |
|-------|------|
| `studworks-engine-core` | World, parts, transforms |
| `studworks-player-system` | Players and characters |
| `studworks-physics` | Rapier3D (server-side) |
| `studworks-net-proto` | Session protocol + authority |
| `studworks-net-transport` | QUIC (quinn) |
| `studworks-game-server` | LAN game server |
| `studworks-desktop-client` | Headless / join client and experimental windowed renderer |

## Build and test

```bash
cargo test --workspace
cargo run -p studworks-desktop-client -- --headless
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
