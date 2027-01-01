//! Wire protocol shared verbatim by client and server.
//!
//! Dependency-free on purpose (only serde): both sides import this crate
//! so the roster mapping cannot drift. The JSON shapes follow the
//! TypeScript `src/shared/wire.ts` field names so the Node server and the
//! Rust server are interoperable during migration; envelopes carry a
//! `"type"` discriminator exactly like the original.

use serde::{Deserialize, Serialize};

/// One remote player's replicated state, as sent in roster updates.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NetworkPeer {
    pub id: String,
    pub name: String,
    pub x: f32,
    /// Feet height (root y). Missing from older clients → render at 0.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub y: Option<f32>,
    pub z: f32,
    /// Camera/aim yaw.
    pub yaw: f32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pitch: Option<f32>,
    pub health: f32,
    pub alive: bool,
    /// Character facing (root rotation.y), stance and speed for animation.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub face: Option<f32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub speed: Option<f32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub crouched: Option<bool>,
    /// Movement direction sector relative to facing (0 fwd, clockwise).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub dir: Option<u8>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sliding: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub aiming: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub airborne: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub weapon: Option<u8>,
}

/// The client's periodic `state` heartbeat to the server.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PlayerStateMessage {
    pub x: f32,
    pub y: f32,
    pub z: f32,
    pub yaw: f32,
    pub pitch: f32,
    pub face: f32,
    pub speed: f32,
    pub crouched: bool,
    pub dir: u8,
    pub sliding: bool,
    pub aiming: bool,
    pub airborne: bool,
    pub weapon: u8,
    pub health: f32,
    pub alive: bool,
}

/// Announce yourself to a room. The room key is the playlist name, so
/// joining the same playlist from two machines shares one room (the
/// original server's room membership is the playlist too).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct JoinMessage {
    pub name: String,
    pub playlist: String,
}

/// A single shot event (for muzzle FX + authoritative hit validation).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ShotMessage {
    pub from_x: f32,
    pub from_y: f32,
    pub from_z: f32,
    pub dir_x: f32,
    pub dir_y: f32,
    pub dir_z: f32,
    pub weapon: u8,
}

/// Client → server envelope.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "type")]
pub enum ClientMessage {
    #[serde(rename = "join")]
    Join(JoinMessage),
    #[serde(rename = "state")]
    State(PlayerStateMessage),
    #[serde(rename = "shot")]
    Shot(ShotMessage),
}

/// Server → client envelope. The roster is the whole room view.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "type")]
pub enum ServerMessage {
    #[serde(rename = "roster")]
    Roster(RosterMessage),
}

/// Roster update broadcast to room members.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RosterMessage {
    pub peers: Vec<NetworkPeer>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn state_roundtrip() {
        let envelope = ClientMessage::State(PlayerStateMessage {
            x: 1.0, y: 2.0, z: 3.0, yaw: 0.1, pitch: 0.2, face: 0.3,
            speed: 4.0, crouched: false, dir: 0, sliding: false,
            aiming: true, airborne: false, weapon: 0, health: 100.0, alive: true,
        });
        let json = serde_json::to_string(&envelope).unwrap();
        assert!(json.contains(r#""type":"state""#));
        let back: ClientMessage = serde_json::from_str(&json).unwrap();
        match back {
            ClientMessage::State(m) => {
                assert_eq!(m.x, 1.0);
                assert_eq!(m.weapon, 0);
            }
            _ => panic!("wrong variant"),
        }
    }

    #[test]
    fn peer_defaults() {
        let json = r#"{"id":"a","name":"b","x":0.0,"z":0.0,"yaw":0.0,"health":100.0,"alive":true}"#;
        let p: NetworkPeer = serde_json::from_str(json).unwrap();
        assert_eq!(p.y, None);
        assert_eq!(p.weapon, None);
    }

    #[test]
    fn roster_roundtrip() {
        let envelope = ServerMessage::Roster(RosterMessage {
            peers: vec![NetworkPeer {
                id: "1".into(),
                name: "a".into(),
                x: 0.0, y: Some(1.0), z: 2.0, yaw: 0.0, pitch: None,
                health: 100.0, alive: true, face: Some(0.0), speed: Some(5.5),
                crouched: Some(false), dir: Some(0), sliding: Some(false),
                aiming: Some(false), airborne: Some(false), weapon: Some(0),
            }],
        });
        let json = serde_json::to_string(&envelope).unwrap();
        assert!(json.contains(r#""type":"roster""#));
        let back: ServerMessage = serde_json::from_str(&json).unwrap();
        match back {
            ServerMessage::Roster(r) => assert_eq!(r.peers.len(), 1),
        }
    }
}
