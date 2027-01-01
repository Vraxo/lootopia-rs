# Assets

Runtime assets (character glTF, KTX2 surface sets, fonts, audio) are
re-used from the original repository's asset pipeline and will be
copied in per-phase:

- `character/ual-armed.glb` — from `public/assets/ual-armed.glb`
  (Quaternius UAL mannequin + weapon-hold mocap clips, CC0; see the
  original's `assets/UAL-NOTICE.md`).
- `world/tex/*.ktx2` — from `public/assets/world/tex/`.
- `fonts/` — Barlow Condensed + Inter (SIL OFL).
- `audio/` — per `public/audio/ATTRIBUTION.md` (CC0 + locally
  synthesized sources).

Nothing is vendored yet; this branch builds placeholder visuals
(capsule actors, flat-coloured terrain) so the architecture is proven
before the binary payload lands.
