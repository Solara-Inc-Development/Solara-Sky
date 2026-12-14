//! Floating 3D Experience Orb entities (`minecraft:experience_orb`) with magnetic player pull.

use sky_data::generated_entities::id as entity_id;
use uuid::Uuid;

/// Active floating Experience Orb entity (`minecraft:experience_orb`, entity type `50`).
#[derive(Debug, Clone)]
pub struct WorldXpOrb {
    pub entity_id: i32,
    pub uuid: Uuid,
    pub position: [f64; 3],
    pub xp_value: i32,
    pub spawn_tick: u64,
}

impl WorldXpOrb {
    pub const PROTOCOL_ENTITY_TYPE: i32 = entity_id::EXPERIENCE_ORB as i32;
    pub const MAX_LIFETIME_TICKS: u64 = 6000; // 5 minutes Vanilla despawn
    pub const ATTRACT_RADIUS: f64 = 8.0;
    pub const PICKUP_RADIUS: f64 = 1.45;

    pub fn new(entity_id: i32, position: [f64; 3], xp_value: i32, spawn_tick: u64) -> Self {
        Self {
            entity_id,
            uuid: Uuid::new_v4(),
            position,
            xp_value: xp_value.max(1),
            spawn_tick,
        }
    }

    pub const fn is_expired(&self, current_tick: u64) -> bool {
        current_tick.saturating_sub(self.spawn_tick) >= Self::MAX_LIFETIME_TICKS
    }

    /// Pulls this XP orb magnetically toward `target_pos` if within `8.0` blocks.
    /// Returns `true` if the orb moved.
    pub fn step_toward_player(&mut self, target_pos: [f64; 3]) -> bool {
        let dx = target_pos[0] - self.position[0];
        let dy = (target_pos[1] + 0.6) - self.position[1];
        let dz = target_pos[2] - self.position[2];
        let dist_sq = dx * dx + dy * dy + dz * dz;
        if dist_sq <= 1e-6 || dist_sq > Self::ATTRACT_RADIUS * Self::ATTRACT_RADIUS {
            return false;
        }
        let dist = dist_sq.sqrt();
        let strength = (1.0 - dist / Self::ATTRACT_RADIUS).clamp(0.05, 1.0);
        let step = (0.18 + strength * 0.32).min(dist);
        self.position[0] += (dx / dist) * step;
        self.position[1] += (dy / dist) * step;
        self.position[2] += (dz / dist) * step;
        true
    }
}
