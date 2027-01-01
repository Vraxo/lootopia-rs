# Lootopia-rs

A native re-engineering of [Lootopia](https://github.com/Vraxo/Lootopia)
— the Fortnite Chapter 4-era-inspired battle royale slice — in **Rust
and Bevy**. The original repository remains the untouched reference for
identity, appearance, mechanics, assets and behaviour; this codebase is
a greenfield architecture designed for Rust and Bevy from the ground
up, not a translation of the TypeScript implementation.

Read [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md) for the design and
[docs/MIGRATION.md](docs/MIGRATION.md) for the system-by-system map.

## Status

Early foundation (Phase A/B/C start):

- **`lootopia-core`** — the island height field (roads, trails, POIs,
  biome masks, sea), storm rules, weapon table, UE-style movement +
  slide integrator, analytic colliders, seeded RNG + value noise. Pure
  Rust, unit-tested, shared by client/server/bots.
- **`lootopia-sim`** — headless actors, capsule physics vs the height
  field + colliders, analytic combat resolution, bot AI, match flow.
- **`lootopia-client`** — Bevy desktop app: terrain mesh + rings built
  from the shared height field, sun/ambient lighting, sea, third-person
  camera rig (Fortnite FOV model, ADS boom, sprint kick), storm wall,
  lobby/match states, WASD + sprint + crouch/slide + jump + weapons +
  bots, Bevy UI HUD. Placeholder capsule characters until the glTF
  character phase.
- **`lootopia-server`** — Tokio WebSocket dedicated server: playlist
  rooms, 10 Hz roster relay, authoritative PvP hit checks + storm
  damage using the same sim code.
- **`lootopia-protocol`** — wire types shared client/server, shaped to
  the original protocol.

## Build

Requires Rust 1.85+ (`rustup` recommended) and the usual Bevy Linux
native deps (alsa, udev) — see `.github/workflows/ci.yml`.

```sh
cargo run -p lootopia-client      # the game
cargo run -p lootopia-server      # dedicated server (PORT=4173)
cargo test -p lootopia-core -p lootopia-protocol -p lootopia-sim
```

## Controls (in-match)

`Enter` start match · `WASD` move · `Shift` sprint · `Ctrl` tap crouch,
hold while sprinting to slide · `Space` jump · `1/2/3` weapons · `R`
reload · Left mouse fire · Right mouse aim · `Esc` lobby.

## Workspace layout

```
crates/
  lootopia-core      gameplay primitives (no Bevy, no I/O)
  lootopia-protocol  wire types (serde only)
  lootopia-sim       headless simulation (actors, combat, bots, physics)
  lootopia-client    Bevy client
  lootopia-server    Tokio dedicated server
docs/                architecture + migration map
assets/              (to be populated from the original's CC0/OFL assets)
```

## Principles

- Gameplay rules live in pure crates; Bevy renders and schedules, it
  does not own the rules.
- Deterministic worldgen only (seeded RNG); unseeded randomness for
  gameplay jitter, never world geometry.
- Weapons are data; a new weapon is a table row.
- Colliders are load-bearing data (doors toggle by index).
- Preserve the game, not its implementation.
