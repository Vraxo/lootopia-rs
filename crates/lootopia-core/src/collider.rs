//! Analytic collider vocabulary.
//!
//! The island's colliders are data, not physics-engine objects: cylinders
//! for trees/rocks/props, boxes for buildings. Doors toggle by index, so
//! the array order is load-bearing — never insert or reorder.
//!
//! The Bevy client resolves these against the height field; the server
//! resolves the same data for authoritative hit checks. A future
//! `bevy_rapier3d` integration would generate Rapier bodies from this
//! same vocabulary, keeping "bullets blocked by the geometry that
//! blocks movement".

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Collider {
    Cylinder { x: f32, z: f32, radius: f32, height: f32, base_y: f32, enabled: bool },
    Box { x: f32, z: f32, half_x: f32, half_z: f32, height: f32, base_y: f32, yaw: f32, enabled: bool },
}

impl Collider {
    pub fn cylinder(x: f32, z: f32, radius: f32, height: f32, base_y: f32) -> Self {
        Self::Cylinder { x, z, radius, height, base_y, enabled: true }
    }

    pub fn box_(x: f32, z: f32, half_x: f32, half_z: f32, height: f32, base_y: f32, yaw: f32) -> Self {
        Self::Box { x, z, half_x, half_z, height, base_y, yaw, enabled: true }
    }

    /// Lowest y of the collider volume.
    #[inline]
    pub fn min_y(&self) -> f32 {
        match *self {
            Self::Cylinder { base_y, .. } | Self::Box { base_y, .. } => base_y,
        }
    }

    /// Highest y of the collider volume.
    #[inline]
    pub fn max_y(&self) -> f32 {
        match *self {
            Self::Cylinder { base_y, height, .. } | Self::Box { base_y, height, .. } => base_y + height,
        }
    }

    /// Disabled colliders (open doors) are skipped by movement and shots.
    #[inline]
    pub fn is_enabled(&self) -> bool {
        match *self {
            Self::Cylinder { enabled, .. } | Self::Box { enabled, .. } => enabled,
        }
    }

    #[inline]
    pub fn set_enabled(&mut self, enabled: bool) {
        match self {
            Self::Cylinder { enabled: e, .. } | Self::Box { enabled: e, .. } => *e = enabled,
        }
    }

    /// Horizontal distance from `(x, z)` to the collider footprint.
    pub fn distance_2d(&self, x: f32, z: f32) -> f32 {
        match *self {
            Self::Cylinder { x: cx, z: cz, radius, .. } => {
                ((x - cx) * (x - cx) + (z - cz) * (z - cz)).sqrt() - radius
            }
            Self::Box { x: cx, z: cz, half_x, half_z, yaw, .. } => {
                let (dx, dz) = (x - cx, z - cz);
                let (s, c) = yaw.sin_cos();
                let lx = dx * c - dz * s;
                let lz = dx * s + dz * c;
                let ox = (lx.abs() - half_x).max(0.0);
                let oz = (lz.abs() - half_z).max(0.0);
                (ox * ox + oz * oz).sqrt()
            }
        }
    }

    /// Does this collider block a capsule at `(x, z)` with `radius`?
    pub fn blocks(&self, x: f32, z: f32, radius: f32) -> bool {
        self.distance_2d(x, z) < radius
    }

    /// Does the collider's footprint contain the point `(x, z)`? Used for
    /// support/ceiling queries (the analytic `spanAt` in the original).
    pub fn contains_2d(&self, x: f32, z: f32) -> bool {
        match *self {
            Self::Cylinder { x: cx, z: cz, radius, .. } => {
                let (dx, dz) = (x - cx, z - cz);
                dx * dx + dz * dz <= radius * radius
            }
            Self::Box { x: cx, z: cz, half_x, half_z, yaw, .. } => {
                let (dx, dz) = (x - cx, z - cz);
                let (s, c) = yaw.sin_cos();
                let lx = dx * c - dz * s;
                let lz = dx * s + dz * c;
                lx.abs() <= half_x && lz.abs() <= half_z
            }
        }
    }
}

/// Append a cylinder collider. Returns its index (doors toggle by index).
pub fn add_cylinder(colliders: &mut Vec<Collider>, x: f32, z: f32, radius: f32, height: f32, base_y: f32) -> usize {
    colliders.push(Collider::cylinder(x, z, radius, height, base_y));
    colliders.len() - 1
}

/// Append a box collider. Returns its index.
pub fn add_box(colliders: &mut Vec<Collider>, x: f32, z: f32, half_x: f32, half_z: f32, height: f32, base_y: f32, yaw: f32) -> usize {
    colliders.push(Collider::box_(x, z, half_x, half_z, height, base_y, yaw));
    colliders.len() - 1
}

/// Append a box spanning `[min_y, max_y]` (the TS builder convention).
pub fn add_box_span(
    colliders: &mut Vec<Collider>,
    x: f32,
    z: f32,
    half_x: f32,
    half_z: f32,
    yaw: f32,
    min_y: f32,
    max_y: f32,
) -> usize {
    add_box(colliders, x, z, half_x, half_z, max_y - min_y, min_y, yaw)
}

/// Append a cylinder spanning `[min_y, max_y]`.
pub fn add_cylinder_span(colliders: &mut Vec<Collider>, x: f32, z: f32, radius: f32, min_y: f32, max_y: f32) -> usize {
    add_cylinder(colliders, x, z, radius, max_y - min_y, min_y)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cylinder_blocks_inside() {
        let c = Collider::cylinder(0.0, 0.0, 1.0, 3.0, 0.0);
        assert!(c.blocks(0.0, 0.0, 0.4));
        assert!(!c.blocks(5.0, 0.0, 0.4));
    }

    #[test]
    fn box_blocks_inside() {
        let c = Collider::box_(0.0, 0.0, 2.0, 1.0, 3.0, 0.0, 0.0);
        assert!(c.blocks(0.0, 0.0, 0.4));
        assert!(!c.blocks(5.0, 0.0, 0.4));
    }
}
