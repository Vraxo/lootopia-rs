//! Weapon table: data, not branches.
//!
//! A new weapon is a new row. All stats, ammo and HUD text flow from
//! here so combat, HUD sync and match reset cannot drift.

/// Weapon slot index.
pub const SLOT_RIFLE: usize = 0;
pub const SLOT_SHOTGUN: usize = 1;
pub const SLOT_POTION: usize = 2;
pub const SLOT_COUNT: usize = 3;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WeaponKind {
    Rifle,
    Shotgun,
    ShieldPotion,
}

#[derive(Debug, Clone, Copy)]
pub struct WeaponDef {
    pub kind: WeaponKind,
    pub name: &'static str,
    pub damage: f32,
    pub range: f32,
    pub fire_rate: f32,
    pub mag_size: usize,
    pub reserve: usize,
    pub reload_time: f32,
    pub spread_hip: f32,
    pub spread_ads: f32,
    pub pellets: usize,
}

pub const WEAPON_DEFS: [WeaponDef; SLOT_COUNT] = [
    WeaponDef {
        kind: WeaponKind::Rifle,
        name: "Rifle",
        damage: 22.0,
        range: 120.0,
        fire_rate: 8.0,
        mag_size: 30,
        reserve: 90,
        reload_time: 1.8,
        spread_hip: 0.018,
        spread_ads: 0.004,
        pellets: 1,
    },
    WeaponDef {
        kind: WeaponKind::Shotgun,
        name: "Shotgun",
        damage: 11.0,
        range: 28.0,
        fire_rate: 1.4,
        mag_size: 6,
        reserve: 24,
        reload_time: 2.6,
        spread_hip: 0.055,
        spread_ads: 0.035,
        pellets: 8,
    },
    WeaponDef {
        kind: WeaponKind::ShieldPotion,
        name: "Shield Potion",
        damage: 0.0,
        range: 0.0,
        fire_rate: 0.0,
        mag_size: 0,
        reserve: 0,
        reload_time: 0.0,
        spread_hip: 0.0,
        spread_ads: 0.0,
        pellets: 0,
    },
];

/// Per-actor ammo state.
#[derive(Debug, Clone, Copy)]
pub struct AmmoState {
    pub mag: [usize; SLOT_COUNT],
    pub reserve: [usize; SLOT_COUNT],
}

impl AmmoState {
    pub fn full() -> Self {
        let mut mag = [0; SLOT_COUNT];
        let mut reserve = [0; SLOT_COUNT];
        for (i, def) in WEAPON_DEFS.iter().enumerate() {
            mag[i] = def.mag_size;
            reserve[i] = def.reserve;
        }
        Self { mag, reserve }
    }

    pub fn ammo_of(&self, slot: usize) -> usize {
        self.mag[slot]
    }

    pub fn reserve_of(&self, slot: usize) -> usize {
        self.reserve[slot]
    }

    pub fn set_ammo(&mut self, slot: usize, v: usize) {
        self.mag[slot] = v;
    }

    pub fn set_reserve(&mut self, slot: usize, v: usize) {
        self.reserve[slot] = v;
    }

    pub fn reset(&mut self) {
        *self = Self::full();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn full_ammo_matches_table() {
        let a = AmmoState::full();
        for (i, def) in WEAPON_DEFS.iter().enumerate() {
            assert_eq!(a.ammo_of(i), def.mag_size);
            assert_eq!(a.reserve_of(i), def.reserve);
        }
    }
}
