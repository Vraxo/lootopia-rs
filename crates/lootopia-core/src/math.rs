//! Scalar math helpers: clamping, smoothing, angle utilities.
//!
//! Mirrors `src/engine/core/math.ts` in the TypeScript original, but with
//! Rust idioms: `f32` throughout (gameplay), `#[inline]` on hot paths,
//! and state-object smoothing variants that avoid per-frame allocation
//! (the original's "next extraction #1").

/// Clamp `x` to `[min, max]`.
#[inline]
pub fn clamp(x: f32, min: f32, max: f32) -> f32 {
    x.clamp(min, max)
}

/// Clamp to `[0, 1]`.
#[inline]
pub fn clamp01(x: f32) -> f32 {
    x.clamp(0.0, 1.0)
}

/// Smoothstep between `edge0` and `edge1`.
#[inline]
pub fn smoothstep(edge0: f32, edge1: f32, x: f32) -> f32 {
    let t = clamp01((x - edge0) / (edge1 - edge0));
    t * t * (3.0 - 2.0 * t)
}

/// Frame-rate independent exponential damping factor: `1 - exp(-k * dt)`.
#[inline]
pub fn exp_damp(k: f32, dt: f32) -> f32 {
    1.0 - (-k * dt).exp()
}

/// Wrap an angle to `(-PI, PI]`.
pub fn wrap_angle(mut a: f32) -> f32 {
    while a > std::f32::consts::PI {
        a -= std::f32::consts::TAU;
    }
    while a <= -std::f32::consts::PI {
        a += std::f32::consts::TAU;
    }
    a
}

/// Critically-damped angle smoothing (velocity-continuous, no overshoot).
///
/// Returns `(angle, velocity)`. The caller owns the velocity state, so
/// this is allocation-free and safe to call per-frame for many actors.
pub fn smooth_damp_angle(current: f32, target: f32, velocity: f32, smooth_time: f32, dt: f32) -> (f32, f32) {
    let delta = wrap_angle(target - current);
    let omega = 2.0 / smooth_time.max(1e-4);
    let x = omega * dt;
    let exp = (-x).exp();
    let temp = (velocity + omega * delta) * exp;
    let new_velocity = omega * (temp - delta) * exp;
    (current + delta + temp * dt, new_velocity)
}

/// Critically-damped scalar smoothing.
pub fn smooth_damp(current: f32, target: f32, velocity: f32, smooth_time: f32, dt: f32) -> (f32, f32) {
    let delta = target - current;
    let omega = 2.0 / smooth_time.max(1e-4);
    let x = omega * dt;
    let exp = (-x).exp();
    let temp = (velocity + omega * delta) * exp;
    let new_velocity = omega * (temp - delta) * exp;
    (current + delta + temp * dt, new_velocity)
}

/// Distance from point `(x, z)` to segment `a -> b` (2D).
pub fn segment_distance_2d(x: f32, z: f32, ax: f32, az: f32, bx: f32, bz: f32) -> f32 {
    let dx = bx - ax;
    let dz = bz - az;
    let len2 = dx * dx + dz * dz;
    let t = if len2 > 1e-9 {
        clamp01(((x - ax) * dx + (z - az) * dz) / len2)
    } else {
        0.0
    };
    let px = ax + dx * t;
    let pz = az + dz * t;
    ((x - px) * (x - px) + (z - pz) * (z - pz)).sqrt()
}

/// Distance to a polyline. `closed` wraps the last point to the first.
pub fn polyline_distance_2d(x: f32, z: f32, points: &[(f32, f32)], closed: bool) -> f32 {
    if points.is_empty() {
        return f32::INFINITY;
    }
    if points.len() == 1 {
        let (px, pz) = points[0];
        return ((x - px) * (x - px) + (z - pz) * (z - pz)).sqrt();
    }
    let mut best = f32::INFINITY;
    let n = points.len();
    let segs = if closed { n } else { n - 1 };
    for i in 0..segs {
        let (ax, az) = points[i];
        let (bx, bz) = points[(i + 1) % n];
        let d = segment_distance_2d(x, z, ax, az, bx, bz);
        if d < best {
            best = d;
        }
    }
    best
}

/// Distance to the nearest point in a set.
pub fn nearest_point_distance_2d(x: f32, z: f32, points: &[(f32, f32)]) -> f32 {
    let mut best = f32::INFINITY;
    for &(px, pz) in points {
        let d = ((x - px) * (x - px) + (z - pz) * (z - pz)).sqrt();
        if d < best {
            best = d;
        }
    }
    best
}

/// Sample a closed Catmull-Rom spline through `control`, `segments` points.
pub fn sample_closed_spline(control: &[(f32, f32)], segments: usize) -> Vec<(f32, f32)> {
    let n = control.len();
    if n == 0 || segments == 0 {
        return Vec::new();
    }
    let mut out = Vec::with_capacity(segments);
    for i in 0..segments {
        let t = i as f32 / segments as f32 * n as f32;
        let i0 = (t.floor() as usize) % n;
        let frac = t - t.floor();
        let p0 = control[(i0 + n - 1) % n];
        let p1 = control[i0];
        let p2 = control[(i0 + 1) % n];
        let p3 = control[(i0 + 2) % n];
        out.push((catmull_rom(p0.0, p1.0, p2.0, p3.0, frac), catmull_rom(p0.1, p1.1, p2.1, p3.1, frac)));
    }
    out
}

fn catmull_rom(p0: f32, p1: f32, p2: f32, p3: f32, t: f32) -> f32 {
    let t2 = t * t;
    let t3 = t2 * t;
    0.5 * ((2.0 * p1) + (-p0 + p2) * t + (2.0 * p0 - 5.0 * p1 + 4.0 * p2 - p3) * t2 + (-p0 + 3.0 * p1 - 3.0 * p2 + p3) * t3)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn smoothstep_bounds() {
        assert_eq!(smoothstep(0.0, 1.0, -1.0), 0.0);
        assert_eq!(smoothstep(0.0, 1.0, 2.0), 1.0);
        assert!((smoothstep(0.0, 1.0, 0.5) - 0.5).abs() < 1e-6);
    }

    #[test]
    fn wrap_angle_range() {
        // Both triple-π inputs wrap into (-π, π]: 3π lands just under +π,
        // -3π just above -π (float precision at the boundary).
        assert!((wrap_angle(3.0 * std::f32::consts::PI) - std::f32::consts::PI).abs() < 1e-5);
        assert!((wrap_angle(-3.0 * std::f32::consts::PI) - (-std::f32::consts::PI)).abs() < 1e-5);
    }

    #[test]
    fn segment_distance() {
        assert!((segment_distance_2d(0.0, 1.0, -1.0, 0.0, 1.0, 0.0) - 1.0).abs() < 1e-6);
        assert!((segment_distance_2d(5.0, 0.0, -1.0, 0.0, 1.0, 0.0) - 4.0).abs() < 1e-6);
    }
}
