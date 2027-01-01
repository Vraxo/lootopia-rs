//! Actor: the simulated player/bot entity (no rendering).

use lootopia_core::movement::{MoveState, SlideState};
use lootopia_core::weapons::AmmoState;

pub type ActorId = u64;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Team(pub u8);

#[derive(Debug, Clone, Copy)]
pub struct Health {
    pub hp: f32,
    pub shield: f32,
}

impl Health {
    pub fn full() -> Self {
        Self { hp: 100.0, shield: 0.0 }
    }

    pub fn is_alive(&self) -> bool {
        self.hp > 0.0
    }

    /// Apply damage: shield absorbs first. Returns true if killed.
    pub fn damage(&mut self, amount: f32) -> bool {
        let mut remaining = amount;
        if self.shield > 0.0 {
            let absorbed = self.shield.min(remaining);
            self.shield -= absorbed;
            remaining -= absorbed;
        }
        self.hp -= remaining;
        if self.hp <= 0.0 {
            self.hp = 0.0;
            true
        } else {
            false
        }
    }
}

#[derive(Debug, Clone)]
pub struct Actor {
    pub id: ActorId,
    pub name: String,
    pub team: Team,
    pub position: glam::Vec3,
    pub velocity: glam::Vec3,
    pub yaw: f32,
    pub pitch: f32,
    pub face: f32,
    pub health: Health,
    pub ammo: AmmoState,
    pub weapon: usize,
    pub motion: MoveState,
    pub slide: Option<SlideState>,
    pub crouch_toggled: bool,
    pub crouched: bool,
    pub sliding: bool,
    pub sprinting: bool,
    pub aiming: bool,
    pub airborne: bool,
    pub move_speed: f32,
    pub move_sector: u8,
    pub grounded: bool,
    pub reload_remaining: f32,
    pub fire_cooldown: f32,
    pub emoting: bool,
    pub is_bot: bool,
}

impl Actor {
    pub fn new(id: ActorId, name: impl Into<String>, team: Team, position: glam::Vec3) -> Self {
        Self {
            id,
            name: name.into(),
            team,
            position,
            velocity: glam::Vec3::ZERO,
            yaw: 0.0,
            pitch: 0.0,
            face: 0.0,
            health: Health::full(),
            ammo: AmmoState::full(),
            weapon: 0,
            motion: MoveState::default(),
            slide: None,
            crouch_toggled: false,
            crouched: false,
            sliding: false,
            sprinting: false,
            aiming: false,
            airborne: false,
            move_speed: 0.0,
            move_sector: 0,
            grounded: true,
            reload_remaining: 0.0,
            fire_cooldown: 0.0,
            emoting: false,
            is_bot: false,
        }
    }

    pub fn reset_for_match(&mut self, spawn: glam::Vec3) {
        self.position = spawn;
        self.velocity = glam::Vec3::ZERO;
        self.yaw = 0.0;
        self.pitch = 0.0;
        self.face = 0.0;
        self.health = Health::full();
        self.ammo.reset();
        self.weapon = 0;
        self.motion = MoveState::default();
        self.slide = None;
        self.crouch_toggled = false;
        self.crouched = false;
        self.sliding = false;
        self.sprinting = false;
        self.aiming = false;
        self.airborne = false;
        self.move_speed = 0.0;
        self.reload_remaining = 0.0;
        self.fire_cooldown = 0.0;
        self.emoting = false;
        self.grounded = true;
    }
}
