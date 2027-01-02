//! Room registry: playlist-keyed rooms, state relay, authoritative hits.
//!
//! Room membership is the playlist (as in the original server); the
//! server relays player state and validates player-vs-player hit checks
//! using the same combat resolution as the client. Storm damage is also
//! applied server-side so the wall on screen is the line that hurts.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use lootopia_core::collider::Collider;
use lootopia_core::storm::storm_damage_for_radius;
use lootopia_core::weapons::WEAPON_DEFS;
use lootopia_protocol::{
    JoinMessage, NetworkPeer, PlayerStateMessage, RosterMessage, ServerMessage, ShotMessage,
};
use lootopia_sim::actor::{Actor, Team};
use lootopia_sim::combat::{resolve_shot, Shot};

/// Seconds between roster broadcasts.
const TICK_SECS: f32 = 0.1;

#[derive(Default)]
struct RoomsInner {
    rooms: HashMap<String, Room>,
    next_conn: u64,
}

pub struct Room {
    peers: HashMap<u64, PeerState>,
    tx: tokio::sync::broadcast::Sender<String>,
    elapsed: f32,
    /// Island colliders (cottage volumes), shared with the client's sim.
    colliders: Vec<Collider>,
}

pub struct PeerState {
    name: String,
    state: Option<PlayerStateMessage>,
}

/// Thread-safe handle shared with connection tasks.
#[derive(Clone)]
pub struct Rooms {
    inner: Arc<Mutex<RoomsInner>>,
}

impl Rooms {
    pub fn new() -> Self {
        Self { inner: Arc::new(Mutex::new(RoomsInner::default())) }
    }

    /// Join the room for `join.playlist`; returns the connection id and
    /// the broadcast receiver for roster updates.
    pub fn join(&self, join: JoinMessage) -> (u64, tokio::sync::broadcast::Receiver<String>) {
        let mut inner = self.inner.lock().expect("rooms lock");
        let conn = inner.next_conn;
        inner.next_conn += 1;
        let room = inner.rooms.entry(join.playlist).or_insert_with(|| Room {
            peers: HashMap::new(),
            tx: tokio::sync::broadcast::channel(64).0,
            elapsed: 0.0,
            colliders: lootopia_core::poi::build_island_colliders().0,
        });
        room.peers.insert(conn, PeerState { name: join.name, state: None });
        (conn, room.tx.subscribe())
    }

    pub fn leave(&self, conn: u64) {
        let mut inner = self.inner.lock().expect("rooms lock");
        inner.rooms.retain(|_, room| {
            room.peers.remove(&conn);
            !room.peers.is_empty()
        });
    }

    pub fn update_state(&self, conn: u64, state: PlayerStateMessage) {
        let mut inner = self.inner.lock().expect("rooms lock");
        for room in inner.rooms.values_mut() {
            if let Some(peer) = room.peers.get_mut(&conn) {
                peer.state = Some(state);
                return;
            }
        }
    }

    /// Authoritative PvP hit check: resolve the shot against every peer's
    /// replicated state using the shared combat code.
    pub fn handle_shot(&self, conn: u64, shot: ShotMessage) {
        if (shot.weapon as usize) >= WEAPON_DEFS.len() {
            return;
        }
        let mut inner = self.inner.lock().expect("rooms lock");
        let Some(room) = inner.rooms.values_mut().find(|r| r.peers.contains_key(&conn)) else {
            return;
        };
        let actors: Vec<Actor> = room
            .peers
            .iter()
            .filter_map(|(id, peer)| {
                let st = peer.state.as_ref()?;
                if !st.alive {
                    return None;
                }
                let mut actor = Actor::new(*id, peer.name.clone(), Team(0), glam::Vec3::new(st.x, st.y, st.z));
                actor.crouched = st.crouched;
                Some(actor)
            })
            .collect();
        let dir = glam::Vec3::new(shot.dir_x, shot.dir_y, shot.dir_z).normalize_or_zero();
        let shot = Shot {
            origin: glam::Vec3::new(shot.from_x, shot.from_y, shot.from_z),
            direction: dir,
            weapon: shot.weapon as usize,
            shooter: conn,
        };
        if let lootopia_sim::combat::ShotResult::HitActor { target, damage, .. } = resolve_shot(&shot, &actors, &room.colliders) {
            if let Some(peer) = room.peers.get_mut(&target) {
                if let Some(st) = &mut peer.state {
                    let hp = (st.health - damage).max(0.0);
                    if hp <= 0.0 {
                        st.alive = false;
                    }
                    st.health = hp;
                    println!("[combat] conn {conn} hit {target} for {damage:.0} ({hp:.0} left)");
                }
            }
        }
    }

    /// Advance storm damage and broadcast one roster per room.
    pub fn tick(&self) {
        let mut inner = self.inner.lock().expect("rooms lock");
        for room in inner.rooms.values_mut() {
            room.elapsed += TICK_SECS;
            for peer in room.peers.values_mut() {
                if let Some(st) = &mut peer.state {
                    if st.alive {
                        let r = (st.x * st.x + st.z * st.z).sqrt();
                        let dmg = storm_damage_for_radius(r, room.elapsed) as f32 * TICK_SECS;
                        if dmg > 0.0 {
                            let hp = (st.health - dmg).max(0.0);
                            if hp <= 0.0 {
                                st.alive = false;
                            }
                            st.health = hp;
                        }
                    }
                }
            }
            let peers: Vec<NetworkPeer> = room
                .peers
                .iter()
                .map(|(id, peer)| match &peer.state {
                    Some(st) => NetworkPeer {
                        id: id.to_string(),
                        name: peer.name.clone(),
                        x: st.x,
                        y: Some(st.y),
                        z: st.z,
                        yaw: st.yaw,
                        pitch: Some(st.pitch),
                        health: st.health,
                        alive: st.alive,
                        face: Some(st.face),
                        speed: Some(st.speed),
                        crouched: Some(st.crouched),
                        dir: Some(st.dir),
                        sliding: Some(st.sliding),
                        aiming: Some(st.aiming),
                        airborne: Some(st.airborne),
                        weapon: Some(st.weapon),
                    },
                    None => NetworkPeer {
                        id: id.to_string(),
                        name: peer.name.clone(),
                        x: 0.0,
                        y: None,
                        z: 0.0,
                        yaw: 0.0,
                        pitch: None,
                        health: 100.0,
                        alive: true,
                        face: None,
                        speed: None,
                        crouched: None,
                        dir: None,
                        sliding: None,
                        aiming: None,
                        airborne: None,
                        weapon: None,
                    },
                })
                .collect();
            let msg = serde_json::to_string(&ServerMessage::Roster(RosterMessage { peers })).expect("roster json");
            let _ = room.tx.send(msg);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn state(x: f32, y: f32, z: f32) -> PlayerStateMessage {
        PlayerStateMessage {
            x, y, z, yaw: 0.0, pitch: 0.0, face: 0.0, speed: 0.0,
            crouched: false, dir: 0, sliding: false, aiming: false,
            airborne: false, weapon: 0, health: 100.0, alive: true,
        }
    }

    #[test]
    fn relay_and_authoritative_hit() {
        let rooms = Rooms::new();
        let (a, _rx_a) = rooms.join(JoinMessage { name: "a".into(), playlist: "solo".into() });
        let (b, mut rx_b) = rooms.join(JoinMessage { name: "b".into(), playlist: "solo".into() });

        rooms.update_state(a, state(0.0, 0.0, 0.0));
        rooms.update_state(b, state(0.0, 0.0, 10.0));

        // a shoots straight at b: the shared combat resolver applies the damage.
        rooms.handle_shot(
            a,
            ShotMessage { from_x: 0.0, from_y: 1.5, from_z: 0.0, dir_x: 0.0, dir_y: 0.0, dir_z: 1.0, weapon: 0 },
        );
        rooms.tick();

        let msg = rx_b.try_recv().expect("roster broadcast");
        assert!(msg.contains(r#""type":"roster""#));
        assert!(msg.contains("78"), "b should have 78 hp after a 22 damage rifle hit: {msg}");
    }

    #[test]
    fn storm_damage_is_server_authoritative() {
        let rooms = Rooms::new();
        let (a, _rx) = rooms.join(JoinMessage { name: "a".into(), playlist: "solo".into() });
        rooms.update_state(a, state(200.0, 0.0, 0.0));
        for _ in 0..100 {
            rooms.tick();
        }
        let inner = rooms.inner.lock().unwrap();
        let room = inner.rooms.values().next().unwrap();
        let hp = room.peers.values().next().unwrap().state.as_ref().unwrap().health;
        assert!(hp < 100.0, "storm outside the eye should damage the peer, hp={hp}");
    }

    #[test]
    fn leave_cleans_empty_rooms() {
        let rooms = Rooms::new();
        let (a, _rx) = rooms.join(JoinMessage { name: "a".into(), playlist: "duos".into() });
        rooms.leave(a);
        assert!(rooms.inner.lock().unwrap().rooms.is_empty());
    }
}
