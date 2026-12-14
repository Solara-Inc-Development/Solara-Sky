//! Ballistic 3D projectile simulation (`minecraft:arrow`) for Solara-Sky.

use uuid::Uuid;

/// Active 3D arrow projectile flying through the Overworld (`minecraft:arrow`).
#[derive(Debug, Clone)]
pub struct WorldArrow {
    pub entity_id: i32,
    pub uuid: Uuid,
    pub shooter_entity_id: i32,
    pub position: [f64; 3],
    pub prev_position: [f64; 3],
    pub velocity: [f64; 3],
    pub yaw_deg: f32,
    pub pitch_deg: f32,
    pub ticks_alive: u16,
    pub damage: f32,
    pub potion_id: Option<u8>,
}

/// Active thrown splash or lingering potion projectile in flight.
#[derive(Debug, Clone)]
pub struct WorldThrownPotion {
    pub entity_id: i32,
    pub uuid: Uuid,
    pub shooter_entity_id: i32,
    pub is_lingering: bool,
    pub potion_id: u8,
    pub position: [f64; 3],
    pub velocity: [f64; 3],
    pub ticks_alive: u16,
}

impl WorldThrownPotion {
    pub const SPLASH_ENTITY_TYPE: i32 = sky_data::generated_entities::id::SPLASH_POTION as i32;
    pub const LINGERING_ENTITY_TYPE: i32 =
        sky_data::generated_entities::id::LINGERING_POTION as i32;

    pub fn from_aim(
        entity_id: i32,
        shooter_entity_id: i32,
        eye_pos: [f64; 3],
        yaw_deg: f32,
        pitch_deg: f32,
        is_lingering: bool,
        potion_id: u8,
    ) -> Self {
        let yaw_rad = f64::from(yaw_deg).to_radians();
        let pitch_rad = f64::from(pitch_deg.clamp(-89.9, 89.9)).to_radians();
        let cp = pitch_rad.cos();
        let dir = [
            -yaw_rad.sin() * cp,
            -pitch_rad.sin() + 0.10,
            yaw_rad.cos() * cp,
        ];
        let speed = 0.55;
        let start = [
            eye_pos[0] + dir[0] * 0.4,
            eye_pos[1] - 0.1 + dir[1] * 0.4,
            eye_pos[2] + dir[2] * 0.4,
        ];
        Self {
            entity_id,
            uuid: Uuid::new_v4(),
            shooter_entity_id,
            is_lingering,
            potion_id,
            position: start,
            velocity: [dir[0] * speed, dir[1] * speed, dir[2] * speed],
            ticks_alive: 0,
        }
    }

    pub const fn protocol_entity_type(&self) -> i32 {
        if self.is_lingering {
            Self::LINGERING_ENTITY_TYPE
        } else {
            Self::SPLASH_ENTITY_TYPE
        }
    }

    pub fn step_flight(&mut self) {
        self.position[0] += self.velocity[0];
        self.position[1] += self.velocity[1];
        self.position[2] += self.velocity[2];
        self.velocity[0] *= 0.99;
        self.velocity[1] = self.velocity[1] * 0.99 - 0.05;
        self.velocity[2] *= 0.99;
        self.ticks_alive = self.ticks_alive.saturating_add(1);
    }
}

/// Active lingering `minecraft:area_effect_cloud` (`entity_type = 3`) in the world.
#[derive(Debug, Clone)]
pub struct WorldAreaEffectCloud {
    pub entity_id: i32,
    pub uuid: Uuid,
    pub position: [f64; 3],
    pub potion_id: u8,
    pub argb_color: i32,
    pub radius: f32,
    pub min_radius: f32,
    pub wait_ticks: i32,
    pub ticks_alive: i32,
    pub max_duration_ticks: i32,
}

impl WorldAreaEffectCloud {
    pub const PROTOCOL_ENTITY_TYPE: i32 =
        sky_data::generated_entities::id::AREA_EFFECT_CLOUD as i32;

    pub fn new(entity_id: i32, position: [f64; 3], potion_id: u8, argb_color: i32) -> Self {
        Self {
            entity_id,
            uuid: Uuid::new_v4(),
            position,
            potion_id,
            argb_color,
            radius: 3.0,
            min_radius: 0.25,
            wait_ticks: 10,
            ticks_alive: 0,
            max_duration_ticks: 600,
        }
    }

    /// Advances cloud lifetime by 1 tick (`50 ms`); returns `true` when this tick can apply effects.
    pub fn step_tick(&mut self) -> bool {
        self.ticks_alive += 1;
        // Shrinks smoothly over 600 ticks (Vanilla radiusPerTick = -3.0 / 600.0 = -0.005)
        self.radius = (self.radius - 0.005).max(0.0);
        self.ticks_alive > self.wait_ticks && self.ticks_alive % 5 == 0
    }

    pub fn consume_on_use(&mut self) {
        self.radius = (self.radius - 0.5).max(0.0);
    }

    pub fn is_expired(&self) -> bool {
        self.ticks_alive >= self.max_duration_ticks || self.radius < self.min_radius
    }
}

impl WorldArrow {
    pub const PROTOCOL_ENTITY_TYPE: i32 = sky_data::generated_entities::id::ARROW as i32;
    pub const BASE_DAMAGE: f32 = 8.0;
    pub const MAX_LIFETIME_TICKS: u16 = 120;

    /// Spawns a full-draw bow arrow from `eye_pos` using standard Minecraft `(yaw_deg, pitch_deg)`.
    pub fn from_aim(
        entity_id: i32,
        shooter_entity_id: i32,
        eye_pos: [f64; 3],
        yaw_deg: f32,
        pitch_deg: f32,
    ) -> Self {
        Self::from_aim_with_power(entity_id, shooter_entity_id, eye_pos, yaw_deg, pitch_deg, 0)
    }

    /// Spawns a bow arrow boosted by `Power` enchantment (`+25% * (power_level + 1)` when `power_level > 0`).
    pub fn from_aim_with_power(
        entity_id: i32,
        shooter_entity_id: i32,
        eye_pos: [f64; 3],
        yaw_deg: f32,
        pitch_deg: f32,
        power_level: u8,
    ) -> Self {
        let yaw_rad = f64::from(yaw_deg).to_radians();
        let pitch_rad = f64::from(pitch_deg).to_radians();
        let cp = pitch_rad.cos();
        let dir = [-yaw_rad.sin() * cp, -pitch_rad.sin(), yaw_rad.cos() * cp];
        let speed = 1.45; // ~29 blocks/sec (50 ms tick)
        let start = [
            eye_pos[0] + dir[0] * 0.45,
            eye_pos[1] - 0.10 + dir[1] * 0.45,
            eye_pos[2] + dir[2] * 0.45,
        ];
        let damage = if power_level > 0 {
            Self::BASE_DAMAGE * (1.0 + 0.25 * f32::from(power_level + 1))
        } else {
            Self::BASE_DAMAGE
        };
        Self {
            entity_id,
            uuid: Uuid::new_v4(),
            shooter_entity_id,
            position: start,
            prev_position: start,
            velocity: [dir[0] * speed, dir[1] * speed, dir[2] * speed],
            yaw_deg,
            pitch_deg,
            ticks_alive: 0,
            damage,
            potion_id: None,
        }
    }

    pub fn with_potion(mut self, potion_id: Option<u8>) -> Self {
        self.potion_id = potion_id;
        self
    }

    /// Advances ballistic trajectory by 1 server tick (`50 ms`: velocity + drag + gravity).
    pub fn step_flight(&mut self) {
        self.prev_position = self.position;
        self.position[0] += self.velocity[0];
        self.position[1] += self.velocity[1];
        self.position[2] += self.velocity[2];
        self.velocity[0] *= 0.99;
        self.velocity[1] = self.velocity[1] * 0.99 - 0.05;
        self.velocity[2] *= 0.99;
        let horiz = (self.velocity[0] * self.velocity[0] + self.velocity[2] * self.velocity[2])
            .sqrt()
            .max(1e-6);
        self.pitch_deg = (-self.velocity[1].atan2(horiz).to_degrees()) as f32;
        self.ticks_alive = self.ticks_alive.saturating_add(1);
    }

    pub const fn is_expired(&self) -> bool {
        self.ticks_alive >= Self::MAX_LIFETIME_TICKS
    }

    /// Checks swept segment `[prev_position -> position]` against an expanded entity AABB.
    pub fn intersects_target(&self, feet_pos: [f64; 3], half_w: f64, height: f64) -> bool {
        let pad = 0.25;
        let min_b = [
            feet_pos[0] - half_w - pad,
            feet_pos[1] - pad,
            feet_pos[2] - half_w - pad,
        ];
        let max_b = [
            feet_pos[0] + half_w + pad,
            feet_pos[1] + height + pad,
            feet_pos[2] + half_w + pad,
        ];
        let seg = [
            self.position[0] - self.prev_position[0],
            self.position[1] - self.prev_position[1],
            self.position[2] - self.prev_position[2],
        ];
        let mut tmin = 0.0f64;
        let mut tmax = 1.0f64;
        for axis in 0..3 {
            if seg[axis].abs() < 1e-9 {
                if self.prev_position[axis] < min_b[axis] || self.prev_position[axis] > max_b[axis]
                {
                    return false;
                }
            } else {
                let inv = 1.0 / seg[axis];
                let mut t1 = (min_b[axis] - self.prev_position[axis]) * inv;
                let mut t2 = (max_b[axis] - self.prev_position[axis]) * inv;
                if t1 > t2 {
                    std::mem::swap(&mut t1, &mut t2);
                }
                tmin = tmin.max(t1);
                tmax = tmax.min(t2);
                if tmin > tmax {
                    return false;
                }
            }
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn arrow_flies_forward_and_detects_target_intersection() {
        // yaw = 0 in Minecraft faces +Z
        let mut arrow = WorldArrow::from_aim(500, 1, [0.0, 1.62, 0.0], 0.0, 0.0);
        arrow.step_flight();
        assert!(arrow.position[2] > 1.5);
        assert!(arrow.intersects_target([0.0, 0.0, 1.8], 0.4, 1.95));
        assert!(!arrow.intersects_target([10.0, 0.0, 1.8], 0.4, 1.95));
    }
}
