//! Match flow: lobby → drop → storm → end. Owns the actor list and
//! the match clock. Rendering and networking observe this state;
//! they never mutate it directly.

use crate::actor::{Actor, ActorId, Team};
use lootopia_core::collider::Collider;
use lootopia_core::storm::{storm_damage_for_radius, storm_radius_at};
use lootopia_core::terrain::terrain_height_at;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Playlist {
    Solo,
    Duos,
    Squads,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MatchPhase {
    Lobby,
    InMatch,
    Ended,
}

/// The authoritative simulation state.
pub struct World {
    pub actors: Vec<Actor>,
    pub colliders: Vec<Collider>,
    pub elapsed: f32,
    pub phase: MatchPhase,
    pub playlist: Playlist,
    next_id: ActorId,
}

impl World {
    pub fn new(playlist: Playlist) -> Self {
        Self {
            actors: Vec::new(),
            colliders: Vec::new(),
            elapsed: 0.0,
            phase: MatchPhase::Lobby,
            playlist,
            next_id: 1,
        }
    }

    pub fn spawn_actor(&mut self, name: impl Into<String>, team: Team, position: glam::Vec3) -> ActorId {
        let id = self.next_id;
        self.next_id += 1;
        self.actors.push(Actor::new(id, name, team, position));
        id
    }

    pub fn actor(&self, id: ActorId) -> Option<&Actor> {
        self.actors.iter().find(|a| a.id == id)
    }

    pub fn actor_mut(&mut self, id: ActorId) -> Option<&mut Actor> {
        self.actors.iter_mut().find(|a| a.id == id)
    }

    pub fn start_match(&mut self) {
        self.elapsed = 0.0;
        self.phase = MatchPhase::InMatch;
        // Scatter spawns around the island centre on terrain.
        for (i, actor) in self.actors.iter_mut().enumerate() {
            let a = i as f32 * 1.256;
            let r = 30.0 + (i % 5) as f32 * 6.0;
            let x = a.cos() * r;
            let z = a.sin() * r;
            actor.reset_for_match(glam::Vec3::new(x, terrain_height_at(x, z), z));
        }
    }

    /// Advance the match clock and apply storm damage.
    pub fn tick_storm(&mut self, dt: f32) {
        if self.phase != MatchPhase::InMatch {
            return;
        }
        self.elapsed += dt;
        for actor in &mut self.actors {
            if !actor.health.is_alive() {
                continue;
            }
            let r = (actor.position.x * actor.position.x + actor.position.z * actor.position.z).sqrt();
            let dmg = storm_damage_for_radius(r, self.elapsed);
            if dmg > 0 {
                actor.health.damage(dmg as f32 * dt);
            }
        }
        // End when one team remains (or none) — but only once somebody has
        // actually been eliminated: a lone player alive from the first tick
        // has not won anything yet.
        let alive_teams: std::collections::HashSet<Team> = self
            .actors
            .iter()
            .filter(|a| a.health.is_alive())
            .map(|a| a.team)
            .collect();
        let any_eliminated = self.actors.iter().any(|a| !a.health.is_alive());
        if alive_teams.len() <= 1 && any_eliminated && !self.actors.is_empty() {
            self.phase = MatchPhase::Ended;
        }
    }

    pub fn storm_radius(&self) -> f32 {
        storm_radius_at(self.elapsed)
    }

    pub fn alive_count(&self) -> usize {
        self.actors.iter().filter(|a| a.health.is_alive()).count()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn storm_kills_outsider() {
        let mut w = World::new(Playlist::Solo);
        w.phase = MatchPhase::InMatch;
        w.elapsed = 0.0;
        let id = w.spawn_actor("a", Team(0), glam::Vec3::new(200.0, 0.0, 0.0));
        for _ in 0..600 {
            w.tick_storm(1.0 / 60.0);
        }
        assert!(!w.actor(id).unwrap().health.is_alive());
    }
}
