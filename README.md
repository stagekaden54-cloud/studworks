# Studworks

Clean-room **Studworks** game engine (Rust).

Not affiliated with Roblox. This repository holds only original Studworks code — networking, physics, client, and server — not a port of any third-party client source tree.

## Workspace

| Crate | Role |
|-------|------|
| `studworks-engine-core` | World, parts, transforms |
| `studworks-player-system` | Players and characters |
| `studworks-physics` | Rapier3D (server-side) |
| `studworks-net-proto` | Session protocol + authority |
| `studworks-net-transport` | QUIC (quinn) |
| `studworks-game-server` | LAN game server |
| `studworks-desktop-client` | Headless / join client (windowed renderer TBD) |

## Build

```bash
cargo test --workspace
cargo run -p studworks-game-server -- 0.0.0.0:7777
cargo run -p studworks-desktop-client -- --join 127.0.0.1:7777 1 Player
```

## Related

- Product / platform blueprint: [studworks-platform](https://github.com/stagekaden54-cloud/studworks-platform)

## License

All rights reserved for now unless a LICENSE file is added later.
