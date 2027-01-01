//! Headless simulation: actors, combat, bots, match flow.
//!
//! No rendering, no Bevy: this crate runs identically on the client
//! (for bots and prediction) and on the server (authoritative).
//! The Bevy client renders `World` state; it never owns gameplay rules.

pub mod actor;
pub mod bots;
pub mod combat;
pub mod match_flow;
pub mod physics;

pub use actor::{Actor, ActorId, Health, Team};
pub use combat::{Shot, ShotResult};
pub use match_flow::{MatchPhase, Playlist, World};
