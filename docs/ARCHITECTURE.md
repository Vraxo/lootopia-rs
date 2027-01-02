# Lootopia-rs — Architecture

This document records the greenfield architecture for the Rust/Bevy
re-engineering of Lootopia, and the reasoning behind every major
decision. The TypeScript repository (`Vraxo/Lootopia`) is the
authoritative reference for identity, appearance, mechanics, assets and
behaviour — **not** for architecture. Nothing here reproduces its module
structure, DOM UI, engine-layer abstraction, or shader-patch kit.

Status markers: **[done]** implemented in this branch, **[next]** the
immediately planned increment, **[planned]** designed for, not built.

---

## 1. Crate layout

```
crates/
  lootopia-core      Pure, Bevy-free gameplay primitives. No rendering, no I/O.
  lootopia-protocol  Wire types shared by client and server. serde only.
  lootopia-sim       Headless simulation: actors, combat, bots, match flow, physics.
  lootopia-client    Bevy desktop client. Owns rendering, input, UI, audio.
  lootopia-server    Tokio dedicated server. Owns rooms, relay, authority.
```

The dependency graph is a line: `client → sim → core` and
`server → sim → core`, with `protocol` on top of `core` only. This makes
three properties true by construction:

1. **Gameplay rules cannot diverge between client, server and bots.**
   The storm clock, damage curve, weapon table and movement integrator
   are one implementation, compiled into every consumer.
2. **The simulation is testable without a GPU or a window.**
   `lootopia-core` and `lootopia-sim` run headless in milliseconds and
   carry the unit tests that guard determinism and rules.
3. **Bevy stays out of the gameplay layer.** Bevy is an excellent
   renderer, scheduler and asset system; it is not the game's rules.
   Keeping ECS representations out of `sim` means the server never pays
   for them and replays/headless benchmarks stay possible.

### Why not one crate?

A single `bevy`-dependent crate would make server logic pull in the
whole renderer (or worse, fork rules into "client truth" and "server
truth" — exactly the drift the original's `wire.ts` fights). Workspace
crates are the cheapest honest boundary in Cargo; five small crates is
not fragmentation, it is the game's actual seam.

---

## 2. Simulation model [done, core only]

### Time

The original deliberately uses clamped variable dt and defers fixed-step
simulation until determinism requires it. We keep that decision — but we
make it *explicit*: `sim_tick` clamps `dt` to ≤ 1/20 s (the original's
clamp), and everything in `sim` is written to be stepped from a
`FixedUpdate` schedule later without changes (pure `fn step(..., dt)`).

### Actors

`Actor` is a plain struct owned by `sim::World`. It is **not** an ECS
entity. Rationale: an actor is a coherent unit with invariants
(alive ⇒ hp > 0, one slide state, one weapon slot); Bevy entities would
scatter those fields across components and require a second source of
truth on the server. Rendering keeps an `ActorId → Entity` map and
copies state — a one-way dataflow that keeps the presentation layer
dumb and replayable. When the roster grows (match-scale), actors can
move into a lightweight SoA store without touching any client code.

### Movement [done]

`lootopia-core::movement` ports the UE-style integrator exactly:
MaxAcceleration 20.48 m/s² (28 sprint), GroundFriction 8.0, BrakingDecel
20.0, BrakingFrictionFactor 2.0; speed tiers run 5.5 / sprint 7.4 /
crouch 3.0 / ADS 3.2 m/s with directional modifiers 1.0 / 0.88 / 0.78
and wading drag. The slide (`step_slide`) carries momentum, steers, and
interacts with the terrain gradient; the hold-vs-tap Ctrl trigger
matches the original's `updateSlideTrigger` semantics.

### Physics [done, baseline]

`sim::physics` integrates capsules (substepped, wall-sliding) against
the **analytic collider vocabulary** — cylinders and oriented boxes, the
same data the original builds at load time. This is a deliberate
decision: Lootopia's world is procedurally placed cylinders/boxes, so a
full physics engine is weight without benefit for movement/hits; the
original's own ENGINE.md calls its Rapier translation + analytic
fallback "Lootopia-specific by design". The collider list stays
load-bearing: doors toggle by index, exactly as in the original. If
ragdolls, vehicles or stacked props arrive, `bevy_xpbd`/Rapier can be
introduced behind `sim::physics` without touching gameplay code.

### Terrain [done]

`lootopia-core::terrain` is the island: layout constants, road/trail
splines, POI yards, snow and meadow masks, sea distance, the road
grading profile, and the exact piecewise-linear `terrain_height_at` of
the triangulated surface. The 1 m lattice is cached once (`OnceLock`),
shared by rendering, placement and physics — what you see is what you
stand on. Ported function-for-function from `terrainHeight.ts` so the
island silhouette is preserved; unit tests pin the centre-above-sea,
far-sea-below-level and unit-normal invariants.

### Storm [done]

`lootopia-core::storm` holds the timing (56 m eye, 65 s hold, 0.18 m/s
close, 12 m floor) and the damage curve. Client, bots and server all
import it — the wall on screen is the line that hurts, guaranteed.

### Weapons [done]

`WEAPON_DEFS` is a table, not branches. Adding a weapon is a row; ammo,
HUD text and match reset all read it. This preserves the original's
"weapons are data" rule as a compile-time shape.

### Combat [done]

`sim::combat` resolves shots as analytic rays against actor capsules
and the collider list — bullets are blocked by the geometry that blocks
movement. The server reuses the *same function* for authoritative hit
checks.

### Bots [done, baseline]

`sim::bots` runs on the same `World` as players: seek the eye, engage
nearest visible enemy with jittered aim, back off when crowded. Bot
behaviour headless-testable; richerbot trees can grow inside this module
without client changes.

---

## 3. Client architecture [done, baseline]

### Plugin decomposition

```
game_state   GameState (Lobby/InMatch) + the Sim resource (authoritative World)
island       terrain meshes, lighting, sea, POI markers
player       input → sim bridge, bots step, visual sync, match transitions
camera       third-person rig (FOV model, boom, ADS, terrain clamp)
storm        storm wall visual
hud          Bevy UI bridge from sim state
```

Every plugin owns one responsibility and communicates through
resources/state only. No host interfaces: Bevy's scheduler *is* the
frame-order contract the original hand-rolled with `Scheduler` +
`IslandUpdateContext`.

### Camera [done]

Ports the Fortnite-exact FOV model: fixed 50.6° vertical base (80°
horizontal at 16:9), ADS pulling the boom over the shoulder instead of
zooming, sprint widening to 62°, slide widening to 56°, sensitivity
scaling with FOV, terrain-clamped boom with fast pull-in / slow pull-out
rates. The camera reads simulation state only; it never mutates it.

### States

`Lobby → InMatch` with `OnEnter`/`OnExit` building and tearing down
match-scoped entities (actor capsules, storm wall). Island is built
once at `Startup`. This replaces the original's lobby/match flow
controller with Bevy's state machine; the flow controller returns
(revives, drop phase, victory screen) as states grow.

---

## 4. Rendering plan

The original renders: splatted PBR terrain over packed KTX2 surface
sets, a three-cascade CSM sun, GPU-clipped streamed grass tiles with
per-blade wind, instanced trees/rocks/plants with cross-dissolve LOD and
scale-aware LOD distances, bent-card foliage with translucency, baked
UV2 lightmaps on kit buildings, a raymarch-free cumulus panorama sky
with live-detail fraying, analytic haze, storm wall + storm fog
injected into every lit material, snow biome, and post (N8AO + grade).

The Bevy-native translation, in dependency order:

1. **[done] Baseline scene** — height-field terrain from the shared
   lattice (inner 1 m mesh + 4/8/16 m rings, seam-free normals from
   padded samples), directional sun with shadow maps, ambient sky tone,
   sea plane, storm wall cylinder.
2. **[done, asset-free] Terrain materials** — the splat masks in
   `lootopia-core::biome` drive a per-vertex colour field (linear
   `ATTRIBUTE_COLOR` on every terrain patch, one material for all);
   the ecology masks, roads, trails, beach, seabed and snow cap read
   exactly the same functions the original splats from. The KTX2
   upgrade (Basis-packed XXXY normal + AO-in-alpha, custom `Material`
   shader) supersedes this when the texture pipeline lands — same
   masks, textures instead of colours.
3. **[baseline done] Vegetation** — deterministic placement from
   `lootopia-core::vegetation` (seeded jittered grid filtered by the
   shared ecology masks: groves/glades, conifer mix, road/trail/yard
   clearance, slope limits), rendered as parented primitive groups
   over four shared meshes/materials. Remaining work: per-species
   generated geometry (port `treeSpecies`/`rocks`/`understoryPlants`),
   GPU instancing with per-instance LOD fade (cross-dissolve, port of
   `patchLodFade`), scale-aware LOD distances, and the grass pass
   (streamed tiles, per-tuft data, wind + player-push vertex shader,
   port of `plantGeometry`/`grassField`).
3b. **[baseline done] Settlements** — `lootopia-core::poi` ports the
   village layout: four cottages per settlement (seeded dims from
   `poi.ts`), per-POI palettes, and the exact collider assembly from
   `cottage.ts` (floor slab, perimeter walls split around the door
   gap, toggleable door collider, porch deck/steps/posts, roof
   volume). The client renders the same volumes from primitives
   (`client::buildings`) with swinging door leaves, emissive lamps,
   and billboarded `Text2d` POI labels. Physics gained the analytic
   subset of the original's grounding: autostep onto collider tops,
   support lookahead, ceiling caps, least-penetration box push-out,
   and disabled-collider skips so open doors are walkable. E toggles
   the nearest door within 3 m. Remaining: kit textures, interiors'
   furniture, chimney smoke, pooled interior point lights, and door
   state over the network.
4. **[planned] Shadows** — Bevy's directional cascades land with
   upstream work; baseline uses a single shadowed directional light.
   Texel snapping and cascade tuning ports the original's parameters.
5. **[planned] Sky + environment** — the analytic gradient + sun glow +
   cloud panorama shader ports directly into a Bevy sky material
   (render-to-texture or fullscreen pass), and a PMREM-style
   environment capture supplies ambient specular (Bevy environment map).
6. **[baseline done] Atmosphere + storm** — distance haze via Bevy
   `DistanceFog` on the camera (linear falloff into the clear colour,
   so the far rings dissolve instead of ending). Still planned: height
   haze in the fragment shaders and storm fog as a shared material
   extension applied to every lit world material — the original's
   `patchStormFog`, expressed as a Bevy material plugin.
7. **[planned] Post** — Bevy post-processing: tonemapping (built-in),
   bloom, AO (SSAO crate or custom), colour grade LUT.
8. **[planned] Characters** — the `ual-armed.glb` pipeline ports
   directly: Bevy loads glTF skinned meshes + animation clips natively;
   clip crossfades via Bevy animation graph; weapon attach to the
   `weapon_socket` bone. No re-posing per frame — the original's rule
   (clips only) survives.

The renderer is designed so every one of these is a `Material` /
`RenderPlugin`-style increment; none of them requires touching
gameplay code, because they all read the same `lootopia-core` masks the
simulation uses.

---

## 5. Networking [done: baseline server]

Decision: **new Rust server, JSON wire protocol v2** shaped to the
original (`type` discriminator envelopes; roster peer fields identical).
The original Node server stays deployable during migration; the protocol
shapes make a compatibility shim trivial if cross-play is ever needed.

- Rooms keyed by playlist (same membership semantics).
- 10 Hz roster broadcast; clients send `state` heartbeats.
- Shots validated server-side with the **same** `sim::combat` resolver.
- Storm damage applied server-side from `lootopia-core::storm`.
- Tokio + tungstenite; one task per connection; broadcast channels per
  room. No game simulation on the server yet — the next step is a
  fixed-step authoritative `sim::World` per room replacing the relay,
  which the crate layout already supports (`server → sim`).

The Bevy client is *not* used as a networking framework; the server is
a separate Tokio binary. If client-side prediction is added later, the
sim crate's pure-step design makes prediction + reconciliation
straightforward (replay inputs from a tick).

---

## 6. Testing [done: core suites]

- `lootopia-core` unit tests: RNG determinism, noise bounds, terrain
  invariants (centre above sea, sea below level, unit normals), storm
  timing/damage, weapon table integrity, collider blocking, movement
  acceleration/braking/slide decay.
- `lootopia-protocol` roundtrip tests (state/roster/envelope shapes,
  optional-field defaults for older peers).
- `lootopia-sim` tests: combat hit/miss geometry, storm kills an
  outsider, capsule falls to ground.
- Planned: golden-heightmap snapshot test (fixed seed ⇒ fixed grid),
  server smoke test (two fake clients join/relay/hit), benchmark scene
  parity harness.

---

## 7. Deliberate deviations from the original

| Original | Here | Why |
| --- | --- | --- |
| Custom `Scheduler` + `IslandUpdateContext` host interfaces | Bevy schedules, plugins, resources | The scheduler *is* Bevy; hosts were dependency-injection for a hand-rolled loop |
| DOM HUD + canvas minimap | Bevy UI | Native; no DOM bridge |
| `onBeforeCompile` shader patch kit | Bevy `Material` + WGSL shaders | First-class materials replace string surgery; cache-key footgun disappears |
| Global `ShaderChunk.fog_*` storm fog | Per-material storm extension | Same decision the original already made (scoped patching), now enforced by the material system |
| Rapier compat physics + analytic fallback | Analytic colliders only (for now) | The island is cylinders/boxes; an engine adds weight without gameplay benefit. Re-introduce behind `sim::physics` if ragdolls arrive |
| Node.js relay server | Tokio server sharing `sim` combat/storm | One implementation of the rules; server authority can deepen without a rewrite |
| clamped variable dt | same, but clamped explicitly in one place | Preserves the original's perf decision; ready for `FixedUpdate` when determinism is needed |
| chunks of 40 m terrain tiles | merged meshes at startup | Rendering baseline; per-tile culling returns with the vegetation pass where it pays |

---

## 8. Risks

- **Bevy version churn** — pinned to 0.16; rendering increments should
  upgrade with release notes rather than fight the ECS across versions.
- **KTX2/Basis packed layout** — Bevy's KTX2 support transcodes UASTC;
  the XXXY normal/AO packing needs the custom material noted above.
  If that proves costly, re-encode the source PNGs (the original keeps
  `assets/world-src` and build scripts) instead of porting the packing.
- **Skinned character fidelity** — the glTF clip set is the ground
  truth; Bevy's animation graph must reproduce crossfade timing before
  any procedural blending is considered.
- **Single-authority client** — the baseline client simulates bots and
  the player authoritatively; online play must move that authority to
  the server (Phase D) before any competitive feature is trusted.
