# Migration map — TypeScript → Rust/Bevy

A working map from the original implementation's systems to the new
architecture. This is a requirements checklist, **not** a translation
table: each row notes where the behaviour lives now and what remains.
Assets and procedural algorithms are reused; code structure is not.

## Phase status

| Phase | Scope | Status |
| --- | --- | --- |
| A — Investigation & architecture | this document + crate layout | **done (baseline)** |
| B — Rendering prototype | terrain, lighting, camera, storm wall | **started** |
| C — Gameplay | movement, combat, bots, match flow | **started (headless + capsule visuals)** |
| D — Multiplayer & desktop | server, lobby, audio, packaging | **server baseline done** |
| E — Optimisation | profiling, LOD, GPU work | not started |

## System map

| Original (`src/…`) | Behaviour to preserve | New home | State |
| --- | --- | --- | --- |
| `engine/core/math.ts` | clamp/smoothstep/expDamp/smoothDamp*, polyline & spline queries | `lootopia-core::math` | done |
| `engine/core/scheduler.ts` | frame order | Bevy schedules + `.chain()` | done |
| `engine/render/shaderPatch.ts` | (infrastructure) | Bevy `Material`s — no equivalent needed | n/a |
| `engine/world/collider.ts` | cylinder/box vocabulary, index-stable doors | `lootopia-core::collider` | done |
| `game/world/terrainHeight.ts` | island layout, height field, masks | `lootopia-core::terrain` | done |
| `game/world/terrain.ts` | chunked terrain mesh, daylight rig | `client::island` | baseline |
| `game/world/roads.ts` | scenic road mesh + fences | pending | planned |
| `game/world/sky.ts` | gradient + sun + clouds dome, PMREM env | pending (Bevy sky material) | planned |
| `game/world/csm.ts` | 3-cascade texel-snapped shadows | Bevy directional cascades | planned |
| `game/world/surface/*` | packed-KTX2 PBR splat materials | `core::biome` vertex colours (same masks) → KTX2 upgrade | baseline (colours) |
| `game/world/biomes.ts` | ecology masks (woodland/conifer/tall grass) | `core::biome` masks, shared by colours + placement | done |
| `game/world/foliage/grassField.ts` | streamed GPU grass tiles, wind, player push | Bevy instance material, ported algorithm | planned |
| `game/world/vegetation/*` | species geometry, InstanceField cross-dissolve LOD, VegetationDirector | `core::vegetation` placement + `client::vegetation` primitives → per-species gen + instancing | baseline (placement) |
| `game/world/structures/*` | cottage kit, doors, interiors, lamps | `core::poi` layout + colliders, `client::buildings` primitives, sim door toggle | baseline (volumes) |
| `game/physics.ts` (analytic) | autostep, support lookahead, ceiling caps, door-gated colliders | `sim::physics::move_body` (same semantics, Rapier-free) | done |
| `game/world/snow.ts` | snow biome, snowman POI | port with world gen | planned |
| `game/world/stormWall.ts` | storm volume, storm fog injection | `client::storm` baseline → shader port | baseline |
| `game/stormRules.ts` | timing + damage | `lootopia-core::storm` | done |
| `game/weapons.ts` | weapon table, ammo helpers | `lootopia-core::weapons` | done |
| `game/movement.ts`, `slide.ts` | UE integrator, tiers, slide | `lootopia-core::movement` | done |
| `game/physics.ts` | capsule move vs colliders + terrain | `lootopia-sim::physics` | done (analytic) |
| `game/aim.ts`, `spread.ts` | crosshair, ADS geometry, spread | pending (camera rig ADS done) | planned |
| `game/combat.ts` | fire, muzzle pool, tracers, damage | `lootopia-sim::combat` + client FX | done (sim), FX pending |
| `game/bots.ts` | bot behaviour | `lootopia-sim::bots` | baseline |
| `game/characters.ts`, `clips.ts` | skinned character, clip crossfade | glTF + Bevy animation | planned |
| `game/cameraRig.ts` | FOV model, boom, ADS shoulder | `client::camera` | done |
| `game/matchFlow.ts` | lobby → match → reset | `lootopia-sim::match_flow` + Bevy states | baseline |
| `game/hud.ts`, `minimap.ts`, `portraits.ts` | HUD | Bevy UI (stats line done) | baseline |
| `game/lobby/*` | lobby stage | Bevy states + scene | planned |
| `game/loadingScreen.ts` | loading | Bevy state + asset pre-pass | planned |
| `audio/*` | synth ambience, music, SFX | Bevy audio + ported synth | planned |
| `game.ts`, `input.ts` | glue + input | Bevy systems (`client::player`) | baseline |
| `game/benchmark.ts` | fixed-camera benchmarks | planned: headless + on-screen benchmark scene | planned |
| `game/quality.ts` | adaptive quality | planned (post-vegetation) | planned |
| `shared/wire.ts` | protocol types | `lootopia-protocol` (v2, same shapes) | done |
| `server/*` | rooms, relay, hit checks | `lootopia-server` (Tokio) | done (baseline) |

## Asset reuse plan

- `public/assets/ual-armed.glb` — character + clips + `weapon_socket`:
  copy into `assets/character/` when the character phase lands (Bevy
  loads glTF natively; no meshopt dependency needed).
- `public/assets/world/tex/*.ktx2` — surface sets: load directly once
  the terrain material lands; keep the original build scripts
  (`scripts/build-world/`) as the regeneration pipeline.
- `public/assets/world/manifest.json` + kit glBs — village kit: same
  manifest shape, loaded by a Rust world-builder.
- `public/basis/` — not needed; Bevy transcodes KTX2 itself.
- Fonts (Barlow Condensed, Inter OFL) — copy into `assets/fonts/` for
  Bevy Text.
- Audio — copy CC0 attribution list (`public/audio/ATTRIBUTION.md`)
  alongside re-used files.

## Wire compatibility

Protocol v2 keeps the original's field names and `"type"` envelopes.
The Node server and the Rust server speak the same roster/state/shot
shapes, so a bridge (or dual-stack client) can cover the migration
window. Unknown message variants are ignored by serde for
forward-compatibility.
