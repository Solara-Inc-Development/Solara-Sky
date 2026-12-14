//! Folia-inspired multi-core regionized world tick scheduler and rolling TPS / MSPT profiler.

use crate::config::PerformanceConfig;
use crate::net::SharedServerState;
use crate::world_state::to_wire_item;
use rayon::prelude::*;
use sky_api::RegionTickSummary;
use sky_protocol::config_play::{encode_block_update, encode_system_chat};
use sky_protocol::entities::{
    encode_add_entity, encode_area_effect_cloud_metadata, encode_entity_metadata_ageable,
    encode_entity_metadata_with_effects, encode_experience_orb_metadata,
    encode_fishing_hook_metadata, encode_remove_entities, encode_set_entity_link,
    encode_set_passengers, encode_teleport_entity,
};
use sky_protocol::generated_packets;
use sky_protocol::survival::{
    encode_block_destruction, encode_container_set_data, encode_container_set_slot_full,
    encode_hurt_animation, encode_level_event, encode_move_vehicle, encode_remove_mob_effect,
    encode_set_experience, encode_set_health, encode_set_player_inventory_slot_full,
    encode_set_time_26_3, encode_take_item_entity, encode_update_mob_effect,
};
use sky_world::farming::{inspect_crop_state, is_farmland_state, step_farming_random_tick};
use sky_world::terrain::worker_threads;
use sky_world::{ChunkPos, OVERWORLD_MIN_Y, generated_blocks};
use std::collections::{HashMap, HashSet, VecDeque};
use std::sync::{Arc, RwLock};
use std::time::{Duration, Instant};
use tracing::{info, warn};

/// Spatial region coordinate grouping `(1 << shift) x (1 << shift)` chunks into an independent
/// parallel simulation unit (Folia region model).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct RegionCoord {
    pub rx: i32,
    pub rz: i32,
}

impl RegionCoord {
    #[inline]
    pub const fn from_chunk(cpos: ChunkPos, shift: u8) -> Self {
        Self {
            rx: cpos.x >> shift,
            rz: cpos.z >> shift,
        }
    }
}

#[derive(Debug, Clone, Copy)]
pub struct TickReport {
    pub tick_number: u64,
    pub tps_5s: f64,
    pub tps_1m: f64,
    pub last_mspt: f64,
    pub avg_mspt_5s: f64,
    pub p95_mspt_5s: f64,
    pub active_regions: usize,
    pub loaded_chunks: usize,
    pub worker_threads: usize,
}

/// Rolling 60-second (`1,200`-tick) MSPT & TPS ring-buffer profiler.
pub struct TickProfiler {
    target_tps: u32,
    inner: RwLock<ProfilerInner>,
}

struct ProfilerInner {
    tick_number: u64,
    samples_ms: VecDeque<f64>,
    active_regions: usize,
    loaded_chunks: usize,
}

impl TickProfiler {
    pub fn new(target_tps: u32) -> Self {
        Self {
            target_tps: target_tps.max(1),
            inner: RwLock::new(ProfilerInner {
                tick_number: 0,
                samples_ms: VecDeque::with_capacity(1200),
                active_regions: 0,
                loaded_chunks: 0,
            }),
        }
    }

    pub fn record_tick(&self, elapsed_ms: f64, active_regions: usize, loaded_chunks: usize) -> u64 {
        let mut g = self.inner.write().expect("profiler lock");
        g.tick_number += 1;
        if g.samples_ms.len() >= 1200 {
            g.samples_ms.pop_front();
        }
        g.samples_ms.push_back(elapsed_ms);
        g.active_regions = active_regions;
        g.loaded_chunks = loaded_chunks;
        g.tick_number
    }

    pub fn snapshot(&self) -> TickReport {
        let g = self.inner.read().expect("profiler lock");
        let max_tps = f64::from(self.target_tps);
        let budget_ms = 1000.0 / max_tps;

        let last_mspt = g.samples_ms.back().copied().unwrap_or(0.0);

        let window_5s = (self.target_tps as usize * 5).min(g.samples_ms.len());
        let (avg_5s, p95_5s) = if window_5s == 0 {
            (0.0, 0.0)
        } else {
            let mut recent: Vec<f64> = g.samples_ms.iter().rev().take(window_5s).copied().collect();
            let sum: f64 = recent.iter().sum();
            recent.sort_by(f64::total_cmp);
            let p95_idx = ((recent.len() * 95) / 100).min(recent.len() - 1);
            (sum / (window_5s as f64), recent[p95_idx])
        };

        let avg_1m = if g.samples_ms.is_empty() {
            0.0
        } else {
            g.samples_ms.iter().sum::<f64>() / (g.samples_ms.len() as f64)
        };

        let tps_5s = if avg_5s <= budget_ms {
            max_tps
        } else {
            (1000.0 / avg_5s).min(max_tps)
        };
        let tps_1m = if avg_1m <= budget_ms {
            max_tps
        } else {
            (1000.0 / avg_1m).min(max_tps)
        };

        TickReport {
            tick_number: g.tick_number,
            tps_5s,
            tps_1m,
            last_mspt,
            avg_mspt_5s: avg_5s,
            p95_mspt_5s: p95_5s,
            active_regions: g.active_regions,
            loaded_chunks: g.loaded_chunks,
            worker_threads: worker_threads(),
        }
    }
}

#[inline]
fn splitmix64(mut x: u64) -> u64 {
    x = x.wrapping_add(0x9E37_79B9_7F4A_7C15);
    x = (x ^ (x >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    x = (x ^ (x >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    x ^ (x >> 31)
}

/// Partitions active simulation chunks into disjoint Folia `RegionCoord` buckets and ticks every
/// region concurrently across `rayon` CPU worker threads.
pub fn run_parallel_region_tick(
    state: &SharedServerState,
    tick_number: u64,
    perf: &PerformanceConfig,
) -> (usize, usize) {
    let shift = perf.region_shift_chunks.min(6);
    let sim_radius = i32::from(state.props.simulation_distance.clamp(2, 12));
    let players = state.world.snapshot_players();

    let mut active_chunks = HashSet::new();
    if players.is_empty() {
        // Keep spawn chunk (0, 0) region warm even while idle
        active_chunks.insert(ChunkPos { x: 0, z: 0 });
    } else {
        for p in &players {
            let pcx = (p.position[0].floor() as i32).div_euclid(16);
            let pcz = (p.position[2].floor() as i32).div_euclid(16);
            for dz in -sim_radius..=sim_radius {
                for dx in -sim_radius..=sim_radius {
                    active_chunks.insert(ChunkPos {
                        x: pcx + dx,
                        z: pcz + dz,
                    });
                }
            }
        }
    }

    // Group active chunks into disjoint Folia spatial regions
    let mut regions: HashMap<RegionCoord, Vec<ChunkPos>> = HashMap::new();
    for cpos in active_chunks {
        regions
            .entry(RegionCoord::from_chunk(cpos, shift))
            .or_default()
            .push(cpos);
    }
    let region_count = regions.len();
    let region_vec: Vec<(RegionCoord, Vec<ChunkPos>)> = regions.into_iter().collect();

    let rts = perf.random_tick_speed;
    if rts == 0 {
        return (region_count, 0);
    }

    let dirt = generated_blocks::default_state::DIRT;
    let grass = generated_blocks::default_state::GRASS_BLOCK;
    let air = generated_blocks::default_state::AIR;

    // Parallel Folia region execution across all CPU cores!
    let updates: Vec<(i32, i32, i32, u32)> = state.world.with_chunks_read(|chunk_map| {
        region_vec
            .par_iter()
            .flat_map_iter(|(rcoord, chunk_coords)| {
                let mut local_updates = Vec::new();
                let mut rng = splitmix64(
                    tick_number ^ ((rcoord.rx as i64 as u64) << 32) ^ (rcoord.rz as i64 as u64),
                );

                for &cpos in chunk_coords {
                    let Some(chunk) = chunk_map.get(&cpos) else {
                        continue;
                    };
                    for (sec_idx, sec) in chunk.sections.iter().enumerate() {
                        if sec.is_empty() {
                            continue;
                        }
                        let base_y = OVERWORLD_MIN_Y + (sec_idx as i32) * 16;
                        for _ in 0..rts {
                            rng = splitmix64(rng);
                            let lx = (rng & 0xF) as usize;
                            let ly = ((rng >> 4) & 0xF) as usize;
                            let lz = ((rng >> 8) & 0xF) as usize;
                            let cur_st = sec.get(lx, ly, lz);
                            let wy = base_y + ly as i32;
                            let wx = cpos.x * 16 + lx as i32;
                            let wz = cpos.z * 16 + lz as i32;
                            if cur_st == dirt {
                                if chunk.get_world_block(lx, wy + 1, lz) != air {
                                    continue;
                                }
                                // Check if an in-chunk neighbor has grass to spread from
                                let has_grass_neighbor = (lx > 0
                                    && chunk.get_world_block(lx - 1, wy, lz) == grass)
                                    || (lx < 15 && chunk.get_world_block(lx + 1, wy, lz) == grass)
                                    || (lz > 0 && chunk.get_world_block(lx, wy, lz - 1) == grass)
                                    || (lz < 15 && chunk.get_world_block(lx, wy, lz + 1) == grass);
                                if has_grass_neighbor {
                                    local_updates.push((wx, wy, wz, grass));
                                }
                            } else if is_farmland_state(cur_st)
                                || inspect_crop_state(cur_st).is_some()
                            {
                                let get_block = |gx: i32, gy: i32, gz: i32| {
                                    let gc = ChunkPos {
                                        x: gx.div_euclid(16),
                                        z: gz.div_euclid(16),
                                    };
                                    chunk_map
                                        .get(&gc)
                                        .map(|c| {
                                            c.get_world_block(
                                                gx.rem_euclid(16) as usize,
                                                gy,
                                                gz.rem_euclid(16) as usize,
                                            )
                                        })
                                        .unwrap_or(air)
                                };
                                if let Some(next_st) = step_farming_random_tick(
                                    (wx, wy, wz),
                                    cur_st,
                                    rng >> 16,
                                    get_block,
                                ) {
                                    local_updates.push((wx, wy, wz, next_st));
                                }
                            }
                        }
                    }
                }
                local_updates
            })
            .collect()
    });

    let applied = updates.len();
    for (wx, wy, wz, new_st) in updates {
        if state.world.set_block(wx, wy, wz, new_st) {
            state.world.broadcast_all(
                generated_packets::play::clientbound::BLOCK_UPDATE,
                encode_block_update(wx, wy, wz, new_st),
            );
        }
    }

    // Advance Overworld clock & sync MC 26.3 WorldClock every 20 ticks (1s)
    let (game_time, day_time) = state.world.advance_world_clock();
    if tick_number.is_multiple_of(20) {
        state.world.broadcast_all(
            generated_packets::play::clientbound::SET_TIME,
            encode_set_time_26_3(game_time, day_time, 1.0),
        );
    }

    // Step cellular water/lava flow & fire spread
    let fluid_out = state.world.step_fluids(tick_number);
    for ((wx, wy, wz), new_st) in fluid_out.block_changes {
        state.world.broadcast_all(
            generated_packets::play::clientbound::BLOCK_UPDATE,
            encode_block_update(wx, wy, wz, new_st),
        );
    }
    for cpos in fluid_out.relight_chunks {
        if let Some(cpkt) = state.world.reencode_chunk_packet(cpos) {
            state.world.broadcast_all(
                generated_packets::play::clientbound::LEVEL_CHUNK_WITH_LIGHT,
                cpkt,
            );
        }
    }
    for ((wx, wy, wz), washed_st) in fluid_out.washed_drops {
        if let Some(binfo) = generated_blocks::block_by_state_id(washed_st)
            && let Some((item_id, count)) = sky_entity::block_survival_drop(binfo.name)
        {
            let drop_eid = state
                .next_entity_id
                .fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            let drop = state.world.spawn_item_drop(
                drop_eid,
                item_id,
                count,
                [wx as f64 + 0.5, wy as f64 + 0.35, wz as f64 + 0.5],
            );
            state.world.broadcast_all(
                generated_packets::play::clientbound::ADD_ENTITY,
                encode_add_entity(
                    drop.entity_id,
                    drop.uuid,
                    sky_entity::WorldItemDrop::PROTOCOL_ENTITY_TYPE,
                    drop.position,
                    0.0,
                    0.0,
                ),
            );
        }
    }

    // Step active world mobs, zombie attacks, floating item auto-pickup & natural survival vitals
    let outcome = state.world.step_mobs_and_vitals(tick_number);
    for mob in outcome.moved_mobs {
        state.world.broadcast_all(
            generated_packets::play::clientbound::TELEPORT_ENTITY,
            encode_teleport_entity(mob.entity_id, mob.position, mob.yaw_deg, 0.0, true),
        );
    }
    for baby in outcome.spawned_babies {
        state.world.broadcast_all(
            generated_packets::play::clientbound::ADD_ENTITY,
            encode_add_entity(
                baby.entity_id,
                baby.uuid,
                baby.kind.protocol_entity_type(),
                baby.position,
                baby.yaw_deg,
                0.0,
            ),
        );
        let sheep_opt = (baby.kind == sky_entity::MobKind::Sheep).then_some(baby.sheared);
        state.world.broadcast_all(
            generated_packets::play::clientbound::SET_ENTITY_DATA,
            encode_entity_metadata_ageable(baby.entity_id, baby.is_baby, sheep_opt),
        );
    }
    for (mob_id, is_baby, sheared_opt) in outcome.mob_meta_updates {
        state.world.broadcast_all(
            generated_packets::play::clientbound::SET_ENTITY_DATA,
            encode_entity_metadata_ageable(mob_id, is_baby, sheared_opt),
        );
    }
    for (xp_pos, xp_val) in outcome.breed_xp_spawns {
        let orb_eid = state
            .next_entity_id
            .fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let orb = state.world.spawn_xp_orb(orb_eid, xp_pos, xp_val);
        state.world.broadcast_all(
            generated_packets::play::clientbound::ADD_ENTITY,
            encode_add_entity(
                orb.entity_id,
                orb.uuid,
                sky_entity::WorldXpOrb::PROTOCOL_ENTITY_TYPE,
                orb.position,
                0.0,
                0.0,
            ),
        );
        state.world.broadcast_all(
            generated_packets::play::clientbound::SET_ENTITY_DATA,
            encode_experience_orb_metadata(orb.entity_id, orb.xp_value),
        );
    }
    for orb in outcome.moved_xp_orbs {
        state.world.broadcast_all(
            generated_packets::play::clientbound::TELEPORT_ENTITY,
            encode_teleport_entity(orb.entity_id, orb.position, 0.0, 0.0, false),
        );
    }
    for (orb_id, collector_id) in outcome.collected_xp_orbs {
        crate::sounds::broadcast_xp_pickup_sound(&state.world, collector_id);
        state.world.broadcast_all(
            generated_packets::play::clientbound::REMOVE_ENTITIES,
            encode_remove_entities(&[orb_id]),
        );
    }
    for pid in outcome.levelup_players {
        crate::sounds::broadcast_levelup_sound(&state.world, pid);
    }
    for arrow in outcome.moved_arrows {
        state.world.broadcast_all(
            generated_packets::play::clientbound::TELEPORT_ENTITY,
            encode_teleport_entity(
                arrow.entity_id,
                arrow.position,
                arrow.yaw_deg,
                arrow.pitch_deg,
                false,
            ),
        );
    }
    for proj in outcome.moved_potions {
        state.world.broadcast_all(
            generated_packets::play::clientbound::TELEPORT_ENTITY,
            encode_teleport_entity(proj.entity_id, proj.position, 0.0, 0.0, false),
        );
    }
    for veh in outcome.moved_vehicles {
        state.world.broadcast_all(
            generated_packets::play::clientbound::TELEPORT_ENTITY,
            encode_teleport_entity(veh.entity_id, veh.position, veh.yaw_deg, 0.0, true),
        );
        for &pid in &veh.passengers {
            state.world.send_direct(
                pid,
                generated_packets::play::clientbound::MOVE_VEHICLE,
                encode_move_vehicle(veh.position, veh.yaw_deg, 0.0),
            );
        }
    }
    for (dpos, next_st) in outcome.detector_updates {
        state.world.broadcast_all(
            generated_packets::play::clientbound::BLOCK_UPDATE,
            encode_block_update(dpos.0, dpos.1, dpos.2, next_st),
        );
    }
    for (_pid, vid) in outcome.ejected_players {
        state.world.broadcast_all(
            generated_packets::play::clientbound::SET_PASSENGERS,
            encode_set_passengers(vid, &[]),
        );
    }
    for (fid, hooked_eid, biting) in outcome.hook_meta_updates {
        state.world.broadcast_all(
            generated_packets::play::clientbound::SET_ENTITY_DATA,
            encode_fishing_hook_metadata(fid, hooked_eid, biting),
        );
    }
    for hook in outcome.hook_moved {
        state.world.broadcast_all(
            generated_packets::play::clientbound::TELEPORT_ENTITY,
            encode_teleport_entity(hook.entity_id, hook.position, 0.0, 0.0, false),
        );
        if hook.is_biting() {
            crate::sounds::broadcast_fishing_bite_sound(&state.world, hook.position);
        }
    }
    for (mid, mpos) in outcome.unleashed_mobs {
        state.world.broadcast_all(
            generated_packets::play::clientbound::SET_ENTITY_LINK,
            encode_set_entity_link(mid, 0),
        );
        let drop_eid = state
            .next_entity_id
            .fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let drop = state.world.spawn_item_drop(
            drop_eid,
            sky_data::generated_items::id::LEAD,
            1,
            [mpos[0], mpos[1] + 0.5, mpos[2]],
        );
        state.world.broadcast_all(
            generated_packets::play::clientbound::ADD_ENTITY,
            encode_add_entity(
                drop.entity_id,
                drop.uuid,
                sky_entity::WorldItemDrop::PROTOCOL_ENTITY_TYPE,
                drop.position,
                0.0,
                0.0,
            ),
        );
    }
    for (_tid, pos, _lingering, _potion_id, argb) in outcome.potion_impacts {
        let bpos = (
            pos[0].floor() as i32,
            pos[1].floor() as i32,
            pos[2].floor() as i32,
        );
        state.world.broadcast_all(
            generated_packets::play::clientbound::LEVEL_EVENT,
            encode_level_event(2002, bpos, argb, false),
        );
    }
    for (pos, potion_id, argb) in outcome.pending_clouds {
        let cloud_eid = state
            .next_entity_id
            .fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let cloud = state
            .world
            .spawn_area_effect_cloud(cloud_eid, pos, potion_id, argb);
        state.world.broadcast_all(
            generated_packets::play::clientbound::ADD_ENTITY,
            encode_add_entity(
                cloud.entity_id,
                cloud.uuid,
                sky_projectile::WorldAreaEffectCloud::PROTOCOL_ENTITY_TYPE,
                cloud.position,
                0.0,
                0.0,
            ),
        );
        state.world.broadcast_all(
            generated_packets::play::clientbound::SET_ENTITY_DATA,
            encode_area_effect_cloud_metadata(
                cloud.entity_id,
                cloud.radius,
                cloud.ticks_alive < cloud.wait_ticks,
                cloud.argb_color,
            ),
        );
    }
    for (cid, radius, waiting, argb) in outcome.cloud_updates {
        state.world.broadcast_all(
            generated_packets::play::clientbound::SET_ENTITY_DATA,
            encode_area_effect_cloud_metadata(cid, radius, waiting, argb),
        );
    }
    for (pid, eff_id, amp, dur) in outcome.applied_effects {
        state.world.send_direct(
            pid,
            generated_packets::play::clientbound::UPDATE_MOB_EFFECT,
            encode_update_mob_effect(pid, eff_id, amp, dur),
        );
    }
    for (mob, hurt_yaw, died) in outcome.arrow_hit_mobs {
        crate::sounds::broadcast_arrow_hit_sound(&state.world, mob.entity_id);
        crate::sounds::broadcast_mob_hurt_sound(&state.world, mob.entity_id);
        state.world.broadcast_all(
            generated_packets::play::clientbound::HURT_ANIMATION,
            encode_hurt_animation(mob.entity_id, hurt_yaw),
        );
        if died {
            state.world.broadcast_all(
                generated_packets::play::clientbound::REMOVE_ENTITIES,
                encode_remove_entities(&[mob.entity_id]),
            );
            let (loot_item, loot_cnt) = mob.kind.death_loot();
            let drop_eid = state
                .next_entity_id
                .fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            let drop = state
                .world
                .spawn_item_drop(drop_eid, loot_item, loot_cnt, mob.position);
            state.world.broadcast_all(
                generated_packets::play::clientbound::ADD_ENTITY,
                encode_add_entity(
                    drop.entity_id,
                    drop.uuid,
                    sky_entity::WorldItemDrop::PROTOCOL_ENTITY_TYPE,
                    drop.position,
                    0.0,
                    0.0,
                ),
            );
        } else {
            state.world.broadcast_all(
                generated_packets::play::clientbound::TELEPORT_ENTITY,
                encode_teleport_entity(mob.entity_id, mob.position, mob.yaw_deg, 0.0, true),
            );
        }
    }
    for (pid, vitals) in outcome.xp_updates {
        state.world.send_direct(
            pid,
            generated_packets::play::clientbound::SET_EXPERIENCE,
            encode_set_experience(vitals.xp_progress, vitals.xp_level, vitals.total_xp),
        );
    }
    for (pid, effect_id) in outcome.expired_effects {
        state.world.send_direct(
            pid,
            generated_packets::play::clientbound::REMOVE_MOB_EFFECT,
            encode_remove_mob_effect(pid, effect_id),
        );
    }
    for (victim, hurt_yaw) in outcome.zombie_hits {
        crate::sounds::broadcast_player_hurt_sound(&state.world, victim.entity_id);
        state.world.broadcast_all(
            generated_packets::play::clientbound::HURT_ANIMATION,
            encode_hurt_animation(victim.entity_id, hurt_yaw),
        );
        state.world.send_direct(
            victim.entity_id,
            generated_packets::play::clientbound::SET_HEALTH,
            encode_set_health(
                victim.vitals.health,
                victim.vitals.food,
                victim.vitals.saturation,
            ),
        );
        if victim.vitals.is_dead() {
            state.world.broadcast_all(
                generated_packets::play::clientbound::SYSTEM_CHAT,
                encode_system_chat(&format!("{} was slain by Zombie", victim.username), false),
            );
        }
    }
    for (pid, vitals) in outcome.healed_players {
        state.world.send_direct(
            pid,
            generated_packets::play::clientbound::SET_HEALTH,
            encode_set_health(vitals.health, vitals.food, vitals.saturation),
        );
    }
    for (pid, vitals) in outcome.fluid_hurt_players {
        crate::sounds::broadcast_player_hurt_sound(&state.world, pid);
        state.world.broadcast_all(
            generated_packets::play::clientbound::HURT_ANIMATION,
            encode_hurt_animation(pid, 0.0),
        );
        if vitals.is_dead() {
            state.world.broadcast_all(
                generated_packets::play::clientbound::SYSTEM_CHAT,
                encode_system_chat("Player succumbed to drowning or fire", false),
            );
        }
    }
    for (pid, on_fire, sneaking, sprinting, invisible, glowing, air_supply) in
        outcome.metadata_updates
    {
        state.world.broadcast_all(
            generated_packets::play::clientbound::SET_ENTITY_DATA,
            encode_entity_metadata_with_effects(
                pid, on_fire, sneaking, sprinting, invisible, glowing, air_supply,
            ),
        );
    }
    for (pid, slot, st) in outcome.slot_updates {
        state.world.send_direct(
            pid,
            generated_packets::play::clientbound::SET_PLAYER_INVENTORY,
            encode_set_player_inventory_slot_full(slot, to_wire_item(&st)),
        );
    }
    for (breaker_id, pos, stage) in outcome.crack_updates {
        state.world.broadcast_others(
            breaker_id,
            generated_packets::play::clientbound::BLOCK_DESTRUCTION,
            encode_block_destruction(breaker_id, pos, stage),
        );
    }
    for bu in outcome.brewing_updates {
        for (idx, st) in bu.slots.iter().enumerate() {
            state.world.send_direct(
                bu.player_id,
                generated_packets::play::clientbound::CONTAINER_SET_SLOT,
                encode_container_set_slot_full(
                    bu.container_id,
                    bu.state_id,
                    idx as i16,
                    to_wire_item(st),
                ),
            );
        }
        for (prop_id, val) in bu.data.iter().enumerate() {
            state.world.send_direct(
                bu.player_id,
                generated_packets::play::clientbound::CONTAINER_SET_DATA,
                encode_container_set_data(bu.container_id, prop_id as i16, *val),
            );
        }
    }
    for fu in outcome.furnace_updates {
        for (idx, st) in fu.slots.iter().enumerate() {
            state.world.send_direct(
                fu.player_id,
                generated_packets::play::clientbound::CONTAINER_SET_SLOT,
                encode_container_set_slot_full(
                    fu.container_id,
                    fu.state_id,
                    idx as i16,
                    to_wire_item(st),
                ),
            );
        }
        for (prop_id, val) in fu.data.iter().enumerate() {
            state.world.send_direct(
                fu.player_id,
                generated_packets::play::clientbound::CONTAINER_SET_DATA,
                encode_container_set_data(fu.container_id, prop_id as i16, *val),
            );
        }
    }
    for (drop_id, collector_id, picked_count, inv) in outcome.picked_up_items {
        state.world.broadcast_all(
            generated_packets::play::clientbound::TAKE_ITEM_ENTITY,
            encode_take_item_entity(drop_id, collector_id, picked_count),
        );
        state.world.broadcast_all(
            generated_packets::play::clientbound::REMOVE_ENTITIES,
            encode_remove_entities(&[drop_id]),
        );
        for (slot_idx, st) in inv.main.iter().enumerate() {
            state.world.send_direct(
                collector_id,
                generated_packets::play::clientbound::SET_PLAYER_INVENTORY,
                encode_set_player_inventory_slot_full(slot_idx, to_wire_item(st)),
            );
        }
    }
    if !outcome.despawned_items.is_empty() {
        state.world.broadcast_all(
            generated_packets::play::clientbound::REMOVE_ENTITIES,
            encode_remove_entities(&outcome.despawned_items),
        );
    }

    (region_count, applied)
}

/// Spawns the dedicated `20 TPS` Folia-style regionized tick loop off the async network tasks.
pub fn spawn_region_tick_loop(state: Arc<SharedServerState>) -> tokio::task::JoinHandle<()> {
    tokio::spawn(async move {
        let tps = state.sky_cfg.performance.target_tps.clamp(1, 100);
        let period = Duration::from_nanos(1_000_000_000 / u64::from(tps));
        let mut interval = tokio::time::interval(period);
        interval.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);

        let mut next_tick = 1u64;
        loop {
            interval.tick().await;
            let st_clone = Arc::clone(&state);
            let tick_id = next_tick;
            next_tick += 1;

            let tick_res = tokio::task::spawn_blocking(move || {
                let t0 = Instant::now();
                let (regions, updates) =
                    run_parallel_region_tick(&st_clone, tick_id, &st_clone.sky_cfg.performance);
                let elapsed_ms = t0.elapsed().as_secs_f64() * 1000.0;
                let loaded = st_clone.world.loaded_chunk_count();
                st_clone.profiler.record_tick(elapsed_ms, regions, loaded);
                let report = st_clone.profiler.snapshot();
                st_clone.plugins.fire_tick(&RegionTickSummary {
                    tick_number: report.tick_number,
                    active_regions: report.active_regions,
                    random_updates_applied: updates,
                    last_mspt: report.last_mspt,
                    tps_5s: report.tps_5s,
                });
            })
            .await;

            if let Err(err) = tick_res {
                warn!(error = %err, "parallel region tick worker panicked");
            }

            let autosave = state.sky_cfg.performance.autosave_interval_ticks;
            if autosave > 0 && tick_id.is_multiple_of(autosave) {
                match state.world.save_dirty_chunks(false).await {
                    Ok(saved) if saved > 0 => {
                        info!(
                            saved_chunks = saved,
                            tick = tick_id,
                            "periodic Anvil autosave complete"
                        );
                    }
                    Ok(_) => {}
                    Err(err) => warn!(error = %err, "periodic Anvil autosave failed"),
                }
            }
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn profiler_computes_20_tps_under_budget_and_scales_over_budget() {
        let prof = TickProfiler::new(20);
        for _ in 0..20 {
            prof.record_tick(1.25, 4, 81);
        }
        let fast = prof.snapshot();
        assert_eq!(fast.tick_number, 20);
        assert!((fast.tps_5s - 20.0).abs() < 1e-6);
        assert!(fast.avg_mspt_5s < 2.0);
        assert_eq!(fast.active_regions, 4);

        let overloaded = TickProfiler::new(20);
        for _ in 0..20 {
            overloaded.record_tick(100.0, 8, 400); // 100ms/tick -> 10.0 TPS
        }
        let slow = overloaded.snapshot();
        assert!((slow.tps_5s - 10.0).abs() < 1e-4);
    }
}
