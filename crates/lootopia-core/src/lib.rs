//! Lootopia core: pure-Rust, Bevy-free simulation primitives.
//!
//! Everything here is deterministic, allocation-conscious and unit-tested.
//! It is shared verbatim by the Bevy client, the headless server and the
//! bot AI, so the wall on screen is always the line that hurts.
//!
//! Module map:
//! - [`math`] scalar helpers, smoothing, angle wrapping
//! - [`rng`] seeded RNG (deterministic worldgen only)
//! - [`noise`] value noise / fBm
//! - [`terrain`] island height field, roads, trails, biome masks
//! - [`biome`] ecology masks + terrain vertex colours
//! - [`vegetation`] deterministic tree/rock placement
//! - [`poi`] settlements: cottage layout, palettes, colliders, doors
//! - [`storm`] storm timing + damage rules
//! - [`weapons`] weapon table (data, not branches)
//! - [`movement`] UE-style ground integrator + slide physics
//! - [`collider`] analytic collider vocabulary (cylinder/box)

pub mod biome;
pub mod collider;
pub mod math;
pub mod movement;
pub mod noise;
pub mod poi;
pub mod rng;
pub mod storm;
pub mod terrain;
pub mod vegetation;
pub mod weapons;
