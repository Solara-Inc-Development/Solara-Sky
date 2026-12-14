use anyhow::{Context, Result};
use bytes::Bytes;
use rayon::prelude::*;
use sky_block_entity::{
    BrewingStandBlockEntity, COOK_DURATION_TICKS, ChestBlockEntity, FurnaceBlockEntity,
};
use sky_data::generated_effects::id as effect_id;
use sky_effects::{PlayerEffects, is_instantaneous, potion_color, potion_effects};
use sky_entity::{
    MobKind, PlayerVitals, VehicleKind, WorldItemDrop, WorldMob, WorldVehicle, WorldXpOrb,
    compute_melee_knockback,
};
use sky_inventory::{
    ClickMode, EnchantingOffers, ItemStack, MenuKind, PlayerInventory, WindowSlotView,
    compute_anvil_output, compute_enchant_offers, compute_grindstone_output, count_bookshelves,
    roll_enchantments_for_slot,
};
use sky_projectile::{WorldAreaEffectCloud, WorldArrow, WorldFishingHook, WorldThrownPotion};
use sky_protocol::config_play::{Difficulty, GameMode};
use sky_protocol::packets::ProfileProperty;
use sky_protocol::survival::WireItemStack;
use sky_world::anvil::{AnvilRegion, region_coords, region_file_path};
use sky_world::fluids::{
    FIRE_TICK_DELAY, FluidTickQueue, fluid_at, is_fire, is_lava, is_water_or_waterlogged,
    step_fluid_or_fire_at,
};
use sky_world::mining::crack_stage_from_progress;
use sky_world::terrain::{TerrainGenerator, worker_threads};
use sky_world::{ChunkPos, WorldChunk, generated_blocks};
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::RwLock;
use std::sync::atomic::{AtomicBool, AtomicI64, AtomicU8, Ordering};
use std::time::{Instant, SystemTime, UNIX_EPOCH};
use tokio::sync::broadcast;
use tracing::info;
use uuid::Uuid;

#[derive(Debug, Clone)]
pub enum BroadcastEvent {
    Packet {
        exclude_entity_id: Option<i32>,
        packet_id: i32,
        payload: Bytes,
    },
    DirectPlayer {
        target_entity_id: i32,
        packet_id: i32,
        payload: Bytes,
    },
    Kick {
        target_username_lower: String,
        reason: String,
    },
}

#[derive(Debug, Clone, Copy)]
pub struct ActiveMining {
    pub pos: (i32, i32, i32),
    pub started_at: Instant,
    pub elapsed_ticks: u32,
    pub expected_ticks: u32,
    pub last_stage: Option<u8>,
}

/// Converts an internal `ItemStack` to a zero-alloc `WireItemStack` carrying MC `26.3` components.
pub fn to_wire_item(st: &ItemStack) -> WireItemStack<'_> {
    if st.is_empty() {
        return WireItemStack::EMPTY;
    }
    WireItemStack {
        item_id: st.item_id,
        count: st.count,
        damage: st.damage,
        repair_cost: st.repair_cost,
        potion_id: st.potion_id_opt(),
        enchantments: st.enchantments_slice(),
        stored_enchantments: st.is_enchanted_book(),
        custom_name: st.custom_name_str(),
    }
}

#[derive(Debug, Clone)]
pub struct OpenContainerState {
    pub container_id: i32,
    pub state_id: i32,
    pub menu: MenuKind,
    pub block_pos: Option<(i32, i32, i32)>,
    pub partner_pos: Option<(i32, i32, i32)>,
    pub craft_grid: [ItemStack; 9],
    pub station_slots: [ItemStack; 3],
    pub anvil_rename: String,
    pub anvil_cost: i32,
    pub anvil_right_consumed: u8,
    pub enchant_bookshelves: u8,
    pub enchant_offers: EnchantingOffers,
    pub grindstone_xp_refund: i32,
    pub carried: ItemStack,
    pub drag_slots: Vec<usize>,
    pub drag_button: u8,
}

impl Default for OpenContainerState {
    fn default() -> Self {
        Self {
            container_id: 0,
            state_id: 1,
            menu: MenuKind::Player,
            block_pos: None,
            partner_pos: None,
            craft_grid: [ItemStack::EMPTY; 9],
            station_slots: [ItemStack::EMPTY; 3],
            anvil_rename: String::new(),
            anvil_cost: 0,
            anvil_right_consumed: 0,
            enchant_bookshelves: 0,
            enchant_offers: EnchantingOffers::default(),
            grindstone_xp_refund: 0,
            carried: ItemStack::EMPTY,
            drag_slots: Vec::new(),
            drag_button: 0,
        }
    }
}

#[derive(Debug, Clone)]
pub struct ConnectedPlayer {
    pub entity_id: i32,
    pub username: String,
    pub uuid: Uuid,
    pub properties: Vec<ProfileProperty>,
    pub position: [f64; 3],
    pub yaw_deg: f32,
    pub pitch_deg: f32,
    pub on_ground: bool,
    pub sneaking: bool,
    pub sprinting: bool,
    pub active_mining: Option<ActiveMining>,
    pub container: OpenContainerState,
    pub next_window_id: i32,
    pub game_mode: GameMode,
    pub vitals: PlayerVitals,
    pub inventory: PlayerInventory,
    pub effects: PlayerEffects,
    pub bed_spawn: Option<[f64; 3]>,
    pub step_distance: f64,
    pub enchantment_seed: i32,
    pub riding_entity_id: Option<i32>,
    pub active_fishing_hook: Option<i32>,
    pub mount_screen_eid: Option<i32>,
}

#[derive(Debug, Clone)]
pub struct ContainerClickOutcome {
    pub state_id: i32,
    pub slots: Vec<ItemStack>,
    pub carried: ItemStack,
    pub drops: Vec<ItemStack>,
    pub extra_data: Vec<(i16, i16)>,
    pub xp_vitals: Option<PlayerVitals>,
    pub spawn_xp_orb: Option<([f64; 3], i32)>,
    pub anvil_used: Option<((i32, i32, i32), Option<u32>)>,
    pub grindstone_used: Option<(i32, i32, i32)>,
}

#[derive(Debug, Clone)]
pub struct EnchantButtonOutcome {
    pub container_id: i32,
    pub state_id: i32,
    pub slots: Vec<ItemStack>,
    pub carried: ItemStack,
    pub extra_data: Vec<(i16, i16)>,
    pub vitals: PlayerVitals,
    pub table_pos: (i32, i32, i32),
}

#[derive(Debug, Clone)]
pub struct AnvilRenameOutcome {
    pub container_id: i32,
    pub state_id: i32,
    pub output_slot: ItemStack,
    pub cost: i16,
}

#[derive(Debug, Clone)]
pub enum MobInteractOutcome {
    ShearedSheep {
        mob_id: i32,
        mob_pos: [f64; 3],
        wool_count: u8,
        updated_held: Option<(usize, ItemStack)>,
    },
    EnteredLove {
        mob_id: i32,
        updated_held: (usize, ItemStack),
    },
    FedBaby {
        mob_id: i32,
        grew_up: bool,
        sheared_opt: Option<bool>,
        updated_held: (usize, ItemStack),
    },
    TamedEquine {
        mob_id: i32,
        kind: MobKind,
        variant: i32,
        tamed: bool,
        has_chest: Option<bool>,
        updated_held: Option<(usize, ItemStack)>,
    },
    EquippedMount {
        mob_id: i32,
        kind: MobKind,
        variant: i32,
        tamed: bool,
        has_chest: Option<bool>,
        saddle: bool,
        armor_item: u32,
        updated_held: (usize, ItemStack),
    },
    MountedEntity {
        vehicle_id: i32,
        passengers: Vec<i32>,
        pos: [f64; 3],
        yaw: f32,
    },
    OpenMountInventory {
        mount_eid: i32,
    },
    LeashedMob {
        mob_id: i32,
        holder_eid: i32,
        updated_held: Option<(usize, ItemStack)>,
    },
}

pub type FishingLootCatch = (u32, u8, i32);
pub type MountEquipmentUpdate = (i32, bool, u32);

#[derive(Debug, Clone)]
pub struct MountScreenSnapshot {
    pub container_id: i32,
    pub state_id: i32,
    pub entity_id: i32,
    pub columns: i32,
    pub slots: Vec<ItemStack>,
}

#[derive(Debug, Clone)]
pub struct FurnaceSyncUpdate {
    pub player_id: i32,
    pub container_id: i32,
    pub state_id: i32,
    pub slots: [ItemStack; 3],
    pub data: [i16; 4],
}

#[derive(Debug, Clone)]
pub struct OpenedContainerSnapshot {
    pub container_id: i32,
    pub state_id: i32,
    pub menu: MenuKind,
    pub slots: Vec<ItemStack>,
    pub furnace_data: Option<[i16; 4]>,
    pub extra_data: Vec<(i16, i16)>,
}

#[derive(Debug, Default)]
pub struct FluidWorldTickOutcome {
    pub block_changes: Vec<((i32, i32, i32), u32)>,
    pub relight_chunks: Vec<ChunkPos>,
    pub washed_drops: Vec<((i32, i32, i32), u32)>,
}

#[derive(Debug, Clone)]
pub struct BrewingSyncUpdate {
    pub player_id: i32,
    pub container_id: i32,
    pub state_id: i32,
    pub slots: [ItemStack; 5],
    pub data: [i16; 4],
}

#[derive(Debug, Default)]
pub struct WorldTickOutcome {
    pub moved_mobs: Vec<WorldMob>,
    pub spawned_babies: Vec<WorldMob>,
    pub mob_meta_updates: Vec<(i32, bool, Option<bool>)>,
    pub moved_arrows: Vec<WorldArrow>,
    pub moved_potions: Vec<WorldThrownPotion>,
    pub potion_impacts: Vec<(i32, [f64; 3], bool, u8, i32)>,
    pub pending_clouds: Vec<([f64; 3], u8, i32)>,
    pub cloud_updates: Vec<(i32, f32, bool, i32)>,
    pub applied_effects: Vec<(i32, u32, u8, i32)>,
    pub arrow_hit_mobs: Vec<(WorldMob, f32, bool)>,
    pub moved_xp_orbs: Vec<WorldXpOrb>,
    pub collected_xp_orbs: Vec<(i32, i32)>,
    pub breed_xp_spawns: Vec<([f64; 3], i32)>,
    pub levelup_players: Vec<i32>,
    pub xp_updates: Vec<(i32, PlayerVitals)>,
    pub expired_effects: Vec<(i32, u32)>,
    pub healed_players: Vec<(i32, PlayerVitals)>,
    pub fluid_hurt_players: Vec<(i32, PlayerVitals)>,
    pub metadata_updates: Vec<(i32, bool, bool, bool, bool, bool, i32)>,
    pub zombie_hits: Vec<(ConnectedPlayer, f32)>,
    pub slot_updates: Vec<(i32, usize, ItemStack)>,
    pub crack_updates: Vec<(i32, (i32, i32, i32), u8)>,
    pub furnace_updates: Vec<FurnaceSyncUpdate>,
    pub brewing_updates: Vec<BrewingSyncUpdate>,
    pub picked_up_items: Vec<(i32, i32, u8, PlayerInventory)>,
    pub despawned_items: Vec<i32>,
    pub moved_vehicles: Vec<WorldVehicle>,
    pub detector_updates: Vec<((i32, i32, i32), u32)>,
    pub ejected_players: Vec<(i32, i32)>,
    pub hook_meta_updates: Vec<(i32, Option<i32>, bool)>,
    pub hook_moved: Vec<WorldFishingHook>,
    pub unleashed_mobs: Vec<(i32, [f64; 3])>,
}

/// Thread-safe multi-core procedural Overworld chunk store, zero-copy `Bytes` packet cache,
/// survival player roster, world mobs, 3D arrows, floating item drops, Overworld clock, and Anvil persistence.
pub struct LiveWorld {
    region_dir: PathBuf,
    seed: u64,
    difficulty: AtomicU8,
    generator: TerrainGenerator,
    chunks: RwLock<HashMap<ChunkPos, WorldChunk>>,
    chunk_packet_cache: RwLock<HashMap<ChunkPos, Bytes>>,
    dirty_chunks: RwLock<HashSet<ChunkPos>>,
    players: RwLock<HashMap<i32, ConnectedPlayer>>,
    mobs: RwLock<HashMap<i32, WorldMob>>,
    vehicles: RwLock<HashMap<i32, WorldVehicle>>,
    arrows: RwLock<HashMap<i32, WorldArrow>>,
    thrown_potions: RwLock<HashMap<i32, WorldThrownPotion>>,
    area_clouds: RwLock<HashMap<i32, WorldAreaEffectCloud>>,
    fishing_hooks: RwLock<HashMap<i32, WorldFishingHook>>,
    item_drops: RwLock<HashMap<i32, WorldItemDrop>>,
    xp_orbs: RwLock<HashMap<i32, WorldXpOrb>>,
    chests: RwLock<HashMap<(i32, i32, i32), ChestBlockEntity>>,
    furnaces: RwLock<HashMap<(i32, i32, i32), FurnaceBlockEntity>>,
    brewing_stands: RwLock<HashMap<(i32, i32, i32), BrewingStandBlockEntity>>,
    mount_chests: RwLock<HashMap<i32, [ItemStack; 15]>>,
    fluid_queue: std::sync::Mutex<FluidTickQueue>,
    raining: AtomicBool,
    game_time: AtomicI64,
    day_time: AtomicI64,
    broadcast_tx: broadcast::Sender<BroadcastEvent>,
}

impl LiveWorld {
    pub fn load_or_generate(
        region_dir: PathBuf,
        spawn_radius: i32,
        seed: u64,
        difficulty: Difficulty,
    ) -> Result<Self> {
        std::fs::create_dir_all(&region_dir)
            .with_context(|| format!("create region dir {}", region_dir.display()))?;

        let generator = TerrainGenerator::new(seed);
        let mut region_cache: HashMap<(i32, i32), AnvilRegion> = HashMap::new();
        let mut disk_chunks: Vec<WorldChunk> = Vec::new();
        let mut missing_coords: Vec<ChunkPos> = Vec::new();

        for cz in -spawn_radius..=spawn_radius {
            for cx in -spawn_radius..=spawn_radius {
                let pos = ChunkPos { x: cx, z: cz };
                let rcoords = region_coords(pos);
                if let std::collections::hash_map::Entry::Vacant(e) = region_cache.entry(rcoords) {
                    let path = region_file_path(&region_dir, rcoords.0, rcoords.1);
                    let reg = AnvilRegion::load_or_create(&path)?;
                    e.insert(reg);
                }
                let reg = &region_cache[&rcoords];
                if let Some(saved) = reg.get_chunk(pos)? {
                    disk_chunks.push(saved);
                } else {
                    missing_coords.push(pos);
                }
            }
        }

        let loaded_from_disk = disk_chunks.len();
        let generated_count = missing_coords.len();

        let encoded_disk: Vec<(ChunkPos, WorldChunk, Vec<u8>)> = disk_chunks
            .into_par_iter()
            .map(|chunk| {
                let pos = chunk.pos;
                let pkt = chunk.encode_level_chunk_with_light(false);
                (pos, chunk, pkt)
            })
            .collect();

        let encoded_generated = generator.generate_and_encode_batch_parallel(&missing_coords);

        let total_cap = encoded_disk.len() + encoded_generated.len();
        let mut chunks = HashMap::with_capacity(total_cap);
        let mut packet_cache = HashMap::with_capacity(total_cap);

        for (pos, chunk, pkt) in encoded_disk.into_iter().chain(encoded_generated) {
            packet_cache.insert(pos, Bytes::from(pkt));
            chunks.insert(pos, chunk);
        }

        // Seed 8 diverse Overworld mobs around the spawn meadows (entity IDs 1..=8)
        let mut initial_mobs = HashMap::new();
        let starter_spawns = [
            (1, MobKind::Pig, 16, 8),
            (2, MobKind::Cow, -4, 14),
            (3, MobKind::Sheep, 12, -6),
            (4, MobKind::Chicken, -8, -4),
            (5, MobKind::Zombie, 24, 20),
            (6, MobKind::Skeleton, -20, 22),
            (7, MobKind::Spider, 26, -16),
            (8, MobKind::Creeper, -22, -18),
            (9, MobKind::Horse, 10, 6),
            (10, MobKind::Donkey, -10, 8),
        ];
        for (id, kind, wx, wz) in starter_spawns {
            let sy = (generator.surface_height(wx, wz) + 1) as f64;
            initial_mobs.insert(
                id,
                WorldMob::new(id, kind, [wx as f64 + 0.5, sy, wz as f64 + 0.5]),
            );
        }

        info!(
            worker_threads = worker_threads(),
            generated_chunks = generated_count,
            loaded_from_disk,
            spawned_mobs = initial_mobs.len(),
            "multi-core spawn world initialization complete"
        );

        let (broadcast_tx, _) = broadcast::channel(2048);
        Ok(Self {
            region_dir,
            seed,
            difficulty: AtomicU8::new(difficulty as u8),
            generator,
            chunks: RwLock::new(chunks),
            chunk_packet_cache: RwLock::new(packet_cache),
            dirty_chunks: RwLock::new(HashSet::new()),
            players: RwLock::new(HashMap::new()),
            mobs: RwLock::new(initial_mobs),
            vehicles: RwLock::new(HashMap::new()),
            arrows: RwLock::new(HashMap::new()),
            thrown_potions: RwLock::new(HashMap::new()),
            area_clouds: RwLock::new(HashMap::new()),
            fishing_hooks: RwLock::new(HashMap::new()),
            item_drops: RwLock::new(HashMap::new()),
            xp_orbs: RwLock::new(HashMap::new()),
            chests: RwLock::new(HashMap::new()),
            furnaces: RwLock::new(HashMap::new()),
            brewing_stands: RwLock::new(HashMap::new()),
            mount_chests: RwLock::new(HashMap::new()),
            fluid_queue: std::sync::Mutex::new(FluidTickQueue::new()),
            raining: AtomicBool::new(false),
            game_time: AtomicI64::new(0),
            day_time: AtomicI64::new(1000),
            broadcast_tx,
        })
    }

    pub fn subscribe(&self) -> broadcast::Receiver<BroadcastEvent> {
        self.broadcast_tx.subscribe()
    }

    pub fn seed(&self) -> u64 {
        self.seed
    }

    pub fn difficulty(&self) -> Difficulty {
        Difficulty::from_u8(self.difficulty.load(Ordering::Relaxed)).unwrap_or(Difficulty::Normal)
    }

    pub fn set_difficulty(&self, difficulty: Difficulty) {
        self.difficulty.store(difficulty as u8, Ordering::Relaxed);
    }

    pub fn find_player_by_name(&self, username: &str) -> Option<(i32, String, [f64; 3], GameMode)> {
        let lower = username.to_ascii_lowercase();
        let guard = self.players.read().expect("players read lock");
        guard
            .values()
            .find(|p| p.username.to_ascii_lowercase() == lower)
            .map(|p| (p.entity_id, p.username.clone(), p.position, p.game_mode))
    }

    pub fn send_to_player(&self, target_entity_id: i32, packet_id: i32, payload: impl Into<Bytes>) {
        let _ = self.broadcast_tx.send(BroadcastEvent::DirectPlayer {
            target_entity_id,
            packet_id,
            payload: payload.into(),
        });
    }

    pub fn broadcast_all(&self, packet_id: i32, payload: impl Into<Bytes>) {
        let _ = self.broadcast_tx.send(BroadcastEvent::Packet {
            exclude_entity_id: None,
            packet_id,
            payload: payload.into(),
        });
    }

    pub fn broadcast_others(
        &self,
        sender_entity_id: i32,
        packet_id: i32,
        payload: impl Into<Bytes>,
    ) {
        let _ = self.broadcast_tx.send(BroadcastEvent::Packet {
            exclude_entity_id: Some(sender_entity_id),
            packet_id,
            payload: payload.into(),
        });
    }

    pub fn send_direct(&self, target_entity_id: i32, packet_id: i32, payload: impl Into<Bytes>) {
        let _ = self.broadcast_tx.send(BroadcastEvent::DirectPlayer {
            target_entity_id,
            packet_id,
            payload: payload.into(),
        });
    }

    pub fn kick_player(&self, username: &str, reason: impl Into<String>) {
        let _ = self.broadcast_tx.send(BroadcastEvent::Kick {
            target_username_lower: username.to_ascii_lowercase(),
            reason: reason.into(),
        });
    }

    pub fn clock_snapshot(&self) -> (i64, i64) {
        (
            self.game_time.load(Ordering::Relaxed),
            self.day_time.load(Ordering::Relaxed),
        )
    }

    pub fn advance_world_clock(&self) -> (i64, i64) {
        let gt = self.game_time.fetch_add(1, Ordering::Relaxed) + 1;
        let prev_day = self.day_time.load(Ordering::Relaxed);
        let next_day = (prev_day + 1).rem_euclid(24_000);
        self.day_time.store(next_day, Ordering::Relaxed);
        (gt, next_day)
    }

    pub fn set_day_time(&self, day_ticks: i64) -> (i64, i64) {
        let normalized = day_ticks.rem_euclid(24_000);
        self.day_time.store(normalized, Ordering::Relaxed);
        (self.game_time.load(Ordering::Relaxed), normalized)
    }

    pub fn is_raining(&self) -> bool {
        self.raining.load(Ordering::Relaxed)
    }

    pub fn set_raining(&self, rain: bool) {
        self.raining.store(rain, Ordering::Relaxed);
    }

    pub fn schedule_fluid_pos(&self, pos: (i32, i32, i32), delay: u64) {
        let gt = self.game_time.load(Ordering::Relaxed).max(0) as u64;
        self.fluid_queue
            .lock()
            .expect("fluid queue lock")
            .schedule(gt + delay, pos);
    }

    pub fn schedule_fluid_and_neighbors(&self, pos: (i32, i32, i32)) {
        let gt = self.game_time.load(Ordering::Relaxed).max(0) as u64;
        let offsets = [
            (0, 0, 0),
            (-1, 0, 0),
            (1, 0, 0),
            (0, -1, 0),
            (0, 1, 0),
            (0, 0, -1),
            (0, 0, 1),
        ];
        let mut items = Vec::with_capacity(offsets.len());
        for (dx, dy, dz) in offsets {
            let p = (pos.0 + dx, pos.1 + dy, pos.2 + dz);
            let st = self.get_block(p.0, p.1, p.2);
            let delay = if let Some((kind, _)) = fluid_at(st) {
                kind.tick_delay(false)
            } else if is_fire(st) {
                FIRE_TICK_DELAY
            } else if sky_world::fluids::is_waterlogged(st) {
                sky_world::fluids::WATER_TICK_DELAY
            } else {
                continue;
            };
            items.push((gt + delay, p));
        }
        if !items.is_empty() {
            let mut q = self.fluid_queue.lock().expect("fluid queue lock");
            for (t, p) in items {
                q.schedule(t, p);
            }
        }
    }

    /// Processes up to `256` scheduled fluid & fire ticks due at the current world `game_time`.
    pub fn step_fluids(&self, tick_number: u64) -> FluidWorldTickOutcome {
        let mut out = FluidWorldTickOutcome::default();
        let gt = self.game_time.load(Ordering::Relaxed).max(0) as u64;
        let due = {
            let mut q = self.fluid_queue.lock().expect("fluid queue lock");
            q.pop_due(gt, 256)
        };
        if due.is_empty() {
            return out;
        }
        let raining = self.is_raining();
        let mut relight = HashSet::new();
        for (idx, pos) in due.into_iter().enumerate() {
            let seed = tick_number
                .wrapping_mul(0x9E37_79B9_7F4A_7C15)
                .wrapping_add(idx as u64)
                ^ ((pos.0 as i64 as u64) << 16)
                ^ (pos.2 as i64 as u64);
            let rain_here = raining && !self.has_opaque_above(pos.0, pos.1, pos.2);
            let step = step_fluid_or_fire_at(pos, false, rain_here, seed, &|x, y, z| {
                self.get_block(x, y, z)
            });
            for (dpos, dst) in step.dropped_blocks {
                out.washed_drops.push((dpos, dst));
            }
            let mut changed_positions = Vec::with_capacity(step.edits.len());
            for (epos, est) in step.edits {
                let prev = self.get_block(epos.0, epos.1, epos.2);
                if prev != est && self.set_block(epos.0, epos.1, epos.2, est) {
                    out.block_changes.push((epos, est));
                    changed_positions.push(epos);
                    if sky_world::lighting::block_emission(prev) > 0
                        || sky_world::lighting::block_emission(est) > 0
                    {
                        relight.insert(ChunkPos {
                            x: epos.0.div_euclid(16),
                            z: epos.2.div_euclid(16),
                        });
                    }
                }
            }
            for cpos in changed_positions {
                self.schedule_fluid_and_neighbors(cpos);
            }
            for (spos, delay) in step.schedule_ticks {
                self.schedule_fluid_pos(spos, delay);
            }
        }
        out.relight_chunks = relight.into_iter().collect();
        out
    }

    fn has_opaque_above(&self, x: i32, y: i32, z: i32) -> bool {
        for cy in (y + 1)..(y + 16).min(319) {
            if !generated_blocks::is_air_state(self.get_block(x, cy, z)) {
                return true;
            }
        }
        false
    }

    /// Deposits or withdraws items from a `minecraft:chest` at `pos`, returning `(summary, inventory_changed)`.
    pub fn interact_chest(
        &self,
        entity_id: i32,
        pos: (i32, i32, i32),
        slot: usize,
    ) -> Option<(String, PlayerInventory)> {
        let mut pguard = self.players.write().expect("players lock");
        let player = pguard.get_mut(&entity_id)?;
        let mut cguard = self.chests.write().expect("chests lock");
        let chest = cguard.entry(pos).or_default();

        let held = player.inventory.main[slot];
        let msg = if !held.is_empty() {
            let leftover = chest.deposit(held);
            player.inventory.main[slot] = leftover;
            format!("[Chest] Stored stack -> contents: {}", chest.summary())
        } else if let Some(withdrawn) = chest.withdraw_first() {
            let leftover = player.inventory.insert(withdrawn);
            if !leftover.is_empty() {
                let _ = chest.deposit(leftover);
            }
            format!("[Chest] Withdrew item -> remaining: {}", chest.summary())
        } else {
            "[Chest] Chest is empty (hold an item & right-click to deposit).".to_owned()
        };
        Some((msg, player.inventory.clone()))
    }

    /// Interacts with a `minecraft:furnace` at `pos` (collects smelted output or loads ore/food/fuel).
    pub fn interact_furnace(
        &self,
        entity_id: i32,
        pos: (i32, i32, i32),
        slot: usize,
    ) -> Option<(String, PlayerInventory)> {
        let mut pguard = self.players.write().expect("players lock");
        let player = pguard.get_mut(&entity_id)?;
        let mut fguard = self.furnaces.write().expect("furnaces lock");
        let furnace = fguard.entry(pos).or_default();

        let held = player.inventory.main[slot];
        let (taken, collected) = furnace.interact(held);
        if taken > 0 {
            let _ = player.inventory.consume_slot(slot, taken);
        }
        if let Some(out_stack) = collected {
            let _ = player.inventory.insert(out_stack);
        }
        let summary = format!(
            "[Furnace] In: {}x | Fuel: {}x | Out: {}x | Burn: {}t",
            furnace.input.count, furnace.fuel.count, furnace.output.count, furnace.burn_ticks_left
        );
        Some((summary, player.inventory.clone()))
    }

    /// Removes any Chest or Furnace block entity at `pos` when broken, returning stored stacks to drop!
    pub fn drain_broken_block_entity(&self, pos: (i32, i32, i32)) -> Vec<ItemStack> {
        let mut out = Vec::new();
        if let Some(mut c) = self.chests.write().expect("chests lock").remove(&pos) {
            out.extend(c.drain_all());
        }
        if let Some(mut f) = self.furnaces.write().expect("furnaces lock").remove(&pos) {
            out.extend(f.drain_all());
        }
        if let Some(bs) = self
            .brewing_stands
            .write()
            .expect("brewing_stands lock")
            .remove(&pos)
        {
            out.extend(bs.non_empty_drops());
        }
        out
    }

    pub fn loaded_chunk_count(&self) -> usize {
        self.chunks.read().expect("chunks lock").len()
    }

    pub fn with_chunks_read<R>(&self, f: impl FnOnce(&HashMap<ChunkPos, WorldChunk>) -> R) -> R {
        let guard = self.chunks.read().expect("chunks lock");
        f(&guard)
    }

    pub fn find_online_player(&self, username: &str) -> Option<ConnectedPlayer> {
        let target = username.to_ascii_lowercase();
        self.players
            .read()
            .expect("players lock")
            .values()
            .find(|p| p.username.to_ascii_lowercase() == target)
            .cloned()
    }

    pub async fn get_or_generate_chunk_packets_batch(
        &self,
        coords: &[ChunkPos],
    ) -> Result<Vec<(ChunkPos, Bytes)>> {
        let mut ready: Vec<(ChunkPos, Bytes)> = Vec::with_capacity(coords.len());
        let mut uncached: Vec<ChunkPos> = Vec::new();

        {
            let cache = self.chunk_packet_cache.read().expect("packet cache lock");
            for &pos in coords {
                if let Some(pkt) = cache.get(&pos) {
                    ready.push((pos, pkt.clone()));
                } else {
                    uncached.push(pos);
                }
            }
        }

        if uncached.is_empty() {
            return Ok(ready);
        }

        let mut modified_existing: Vec<WorldChunk> = Vec::new();
        let mut brand_new: Vec<ChunkPos> = Vec::new();
        {
            let guard = self.chunks.read().expect("chunks lock");
            for pos in uncached {
                if let Some(existing) = guard.get(&pos) {
                    modified_existing.push(existing.clone());
                } else {
                    brand_new.push(pos);
                }
            }
        }

        let generator = self.generator;
        let built = tokio::task::spawn_blocking(move || {
            let reencoded: Vec<(ChunkPos, Option<WorldChunk>, Bytes)> = modified_existing
                .into_par_iter()
                .map(|c| {
                    let pos = c.pos;
                    let pkt = Bytes::from(c.encode_level_chunk_with_light(false));
                    (pos, None, pkt)
                })
                .collect();

            let generated: Vec<(ChunkPos, Option<WorldChunk>, Bytes)> = generator
                .generate_and_encode_batch_parallel(&brand_new)
                .into_iter()
                .map(|(pos, chunk, pkt)| (pos, Some(chunk), Bytes::from(pkt)))
                .collect();

            let mut combined = reencoded;
            combined.extend(generated);
            combined
        })
        .await
        .context("join multi-core rayon chunk generation batch")?;

        {
            let mut chunks_guard = self.chunks.write().expect("chunks lock");
            let mut cache_guard = self.chunk_packet_cache.write().expect("packet cache lock");
            for (pos, maybe_new_chunk, pkt) in built {
                if let Some(new_chunk) = maybe_new_chunk {
                    chunks_guard.entry(pos).or_insert(new_chunk);
                }
                cache_guard.insert(pos, pkt.clone());
                ready.push((pos, pkt));
            }
        }

        Ok(ready)
    }

    pub fn get_block(&self, x: i32, y: i32, z: i32) -> u32 {
        let cpos = ChunkPos {
            x: x.div_euclid(16),
            z: z.div_euclid(16),
        };
        let lx = x.rem_euclid(16) as usize;
        let lz = z.rem_euclid(16) as usize;
        let guard = self.chunks.read().expect("chunks lock");
        guard
            .get(&cpos)
            .map(|c| c.get_world_block(lx, y, lz))
            .unwrap_or(generated_blocks::default_state::AIR)
    }

    pub fn set_block(&self, x: i32, y: i32, z: i32, state_id: u32) -> bool {
        if !(-64..320).contains(&y) {
            return false;
        }
        let cpos = ChunkPos {
            x: x.div_euclid(16),
            z: z.div_euclid(16),
        };
        let lx = x.rem_euclid(16) as usize;
        let lz = z.rem_euclid(16) as usize;

        {
            let mut guard = self.chunks.write().expect("chunks lock");
            let chunk = guard
                .entry(cpos)
                .or_insert_with(|| self.generator.generate_chunk(cpos));
            chunk.set_world_block(lx, y, lz, state_id);
        }
        self.chunk_packet_cache
            .write()
            .expect("packet cache lock")
            .remove(&cpos);
        self.dirty_chunks.write().expect("dirty lock").insert(cpos);
        true
    }

    /// Recomputes 24-section Sky & Block lighting for `cpos` (e.g. after Torch/Glowstone edit) and caches the packet.
    pub fn reencode_chunk_packet(&self, cpos: ChunkPos) -> Option<Bytes> {
        let chunk_clone = self
            .chunks
            .read()
            .expect("chunks lock")
            .get(&cpos)
            .cloned()?;
        let pkt = Bytes::from(chunk_clone.encode_level_chunk_with_light(false));
        self.chunk_packet_cache
            .write()
            .expect("packet cache lock")
            .insert(cpos, pkt.clone());
        Some(pkt)
    }

    pub fn snapshot_players(&self) -> Vec<ConnectedPlayer> {
        self.players
            .read()
            .expect("players lock")
            .values()
            .cloned()
            .collect()
    }

    pub fn snapshot_mobs(&self) -> Vec<WorldMob> {
        self.mobs
            .read()
            .expect("mobs lock")
            .values()
            .cloned()
            .collect()
    }

    pub fn snapshot_item_drops(&self) -> Vec<WorldItemDrop> {
        self.item_drops
            .read()
            .expect("item_drops lock")
            .values()
            .cloned()
            .collect()
    }

    pub fn snapshot_arrows(&self) -> Vec<WorldArrow> {
        self.arrows
            .read()
            .expect("arrows lock")
            .values()
            .cloned()
            .collect()
    }

    pub fn spawn_arrow(
        &self,
        entity_id: i32,
        shooter_entity_id: i32,
        eye_pos: [f64; 3],
        yaw_deg: f32,
        pitch_deg: f32,
    ) -> WorldArrow {
        self.spawn_arrow_with_power(entity_id, shooter_entity_id, eye_pos, yaw_deg, pitch_deg, 0)
    }

    pub fn spawn_arrow_with_power(
        &self,
        entity_id: i32,
        shooter_entity_id: i32,
        eye_pos: [f64; 3],
        yaw_deg: f32,
        pitch_deg: f32,
        power_level: u8,
    ) -> WorldArrow {
        self.spawn_arrow_with_potion(
            entity_id,
            shooter_entity_id,
            eye_pos,
            yaw_deg,
            pitch_deg,
            power_level,
            None,
        )
    }

    #[allow(clippy::too_many_arguments)]
    pub fn spawn_arrow_with_potion(
        &self,
        entity_id: i32,
        shooter_entity_id: i32,
        eye_pos: [f64; 3],
        yaw_deg: f32,
        pitch_deg: f32,
        power_level: u8,
        potion_id: Option<u8>,
    ) -> WorldArrow {
        let arrow = WorldArrow::from_aim_with_power(
            entity_id,
            shooter_entity_id,
            eye_pos,
            yaw_deg,
            pitch_deg,
            power_level,
        )
        .with_potion(potion_id);
        self.arrows
            .write()
            .expect("arrows lock")
            .insert(entity_id, arrow.clone());
        arrow
    }

    #[allow(clippy::too_many_arguments)]
    pub fn spawn_thrown_potion(
        &self,
        entity_id: i32,
        shooter_entity_id: i32,
        eye_pos: [f64; 3],
        yaw_deg: f32,
        pitch_deg: f32,
        is_lingering: bool,
        potion_id: u8,
    ) -> WorldThrownPotion {
        let proj = WorldThrownPotion::from_aim(
            entity_id,
            shooter_entity_id,
            eye_pos,
            yaw_deg,
            pitch_deg,
            is_lingering,
            potion_id,
        );
        self.thrown_potions
            .write()
            .expect("thrown_potions lock")
            .insert(entity_id, proj.clone());
        proj
    }

    pub fn spawn_area_effect_cloud(
        &self,
        entity_id: i32,
        position: [f64; 3],
        potion_id: u8,
        argb_color: i32,
    ) -> WorldAreaEffectCloud {
        let cloud = WorldAreaEffectCloud::new(entity_id, position, potion_id, argb_color);
        self.area_clouds
            .write()
            .expect("area_clouds lock")
            .insert(entity_id, cloud.clone());
        cloud
    }

    pub fn snapshot_area_clouds(&self) -> Vec<WorldAreaEffectCloud> {
        self.area_clouds
            .read()
            .expect("area_clouds lock")
            .values()
            .cloned()
            .collect()
    }

    pub fn spawn_vehicle(
        &self,
        entity_id: i32,
        kind: VehicleKind,
        position: [f64; 3],
        yaw_deg: f32,
    ) -> WorldVehicle {
        let v = WorldVehicle::new(entity_id, kind, position, yaw_deg);
        self.vehicles
            .write()
            .expect("vehicles lock")
            .insert(entity_id, v.clone());
        v
    }

    pub fn snapshot_vehicles(&self) -> Vec<WorldVehicle> {
        self.vehicles
            .read()
            .expect("vehicles lock")
            .values()
            .cloned()
            .collect()
    }

    pub fn snapshot_fishing_hooks(&self) -> Vec<WorldFishingHook> {
        self.fishing_hooks
            .read()
            .expect("fishing_hooks lock")
            .values()
            .cloned()
            .collect()
    }

    pub fn spawn_fishing_hook(
        &self,
        entity_id: i32,
        owner_entity_id: i32,
        eye_pos: [f64; 3],
        yaw_deg: f32,
        pitch_deg: f32,
        lure_level: u8,
    ) -> WorldFishingHook {
        let bite_ticks = (60 - i32::from(lure_level.min(3)) * 12).max(15);
        let hook = WorldFishingHook::from_cast(
            entity_id,
            owner_entity_id,
            eye_pos,
            yaw_deg,
            pitch_deg,
            bite_ticks,
        );
        self.fishing_hooks
            .write()
            .expect("fishing_hooks lock")
            .insert(entity_id, hook.clone());
        if let Some(p) = self
            .players
            .write()
            .expect("players lock")
            .get_mut(&owner_entity_id)
        {
            p.active_fishing_hook = Some(entity_id);
        }
        hook
    }

    /// Reels in a player's active fishing bobber, returning `(removed_hook, Option<(item_id, count, xp)>)`.
    pub fn reel_fishing_hook(
        &self,
        owner_entity_id: i32,
        rng_seed: u64,
    ) -> Option<(WorldFishingHook, Option<FishingLootCatch>)> {
        let hook_id = {
            let mut pguard = self.players.write().expect("players lock");
            pguard
                .get_mut(&owner_entity_id)?
                .active_fishing_hook
                .take()?
        };
        let hook = self
            .fishing_hooks
            .write()
            .expect("fishing_hooks lock")
            .remove(&hook_id)?;
        let loot = (hook.in_water && (hook.is_biting() || hook.ticks_alive >= 15))
            .then(|| WorldFishingHook::roll_fishing_loot(rng_seed));
        Some((hook, loot))
    }

    pub fn set_boat_paddles(
        &self,
        rider_entity_id: i32,
        left: bool,
        right: bool,
    ) -> Option<(i32, bool, bool)> {
        let vid = {
            let pguard = self.players.read().expect("players lock");
            pguard.get(&rider_entity_id)?.riding_entity_id?
        };
        let mut vguard = self.vehicles.write().expect("vehicles lock");
        let v = vguard.get_mut(&vid)?;
        if !v.kind.is_boat() {
            return None;
        }
        v.paddle_left = left;
        v.paddle_right = right;
        Some((vid, left, right))
    }

    pub fn move_vehicle_by_rider(
        &self,
        rider_entity_id: i32,
        pos: [f64; 3],
        yaw_deg: f32,
    ) -> Option<(i32, [f64; 3], f32)> {
        let vid = {
            let mut pguard = self.players.write().expect("players lock");
            let p = pguard.get_mut(&rider_entity_id)?;
            let vid = p.riding_entity_id?;
            p.position = [pos[0], pos[1] + 0.35, pos[2]];
            p.yaw_deg = yaw_deg;
            vid
        };
        if let Some(v) = self.vehicles.write().expect("vehicles lock").get_mut(&vid) {
            v.position = pos;
            v.yaw_deg = yaw_deg;
            return Some((vid, pos, yaw_deg));
        }
        if let Some(m) = self.mobs.write().expect("mobs lock").get_mut(&vid) {
            m.position = pos;
            m.yaw_deg = yaw_deg;
            return Some((vid, pos, yaw_deg));
        }
        None
    }

    pub fn dismount_player(&self, player_id: i32) -> Option<(i32, Vec<i32>, [f64; 3])> {
        let (vid, pos) = {
            let mut pguard = self.players.write().expect("players lock");
            let p = pguard.get_mut(&player_id)?;
            let vid = p.riding_entity_id.take()?;
            (vid, p.position)
        };
        if let Some(v) = self.vehicles.write().expect("vehicles lock").get_mut(&vid) {
            v.remove_passenger(player_id);
            return Some((vid, v.passengers.clone(), pos));
        }
        if let Some(m) = self.mobs.write().expect("mobs lock").get_mut(&vid) {
            if m.rider_entity_id == Some(player_id) {
                m.rider_entity_id = None;
            }
            let pass: Vec<i32> = m.rider_entity_id.into_iter().collect();
            return Some((vid, pass, pos));
        }
        None
    }

    pub fn open_mount_screen(&self, player_id: i32, mount_eid: i32) -> Option<MountScreenSnapshot> {
        let (kind, tamed, has_chest, saddle, armor) = {
            let mguard = self.mobs.read().expect("mobs lock");
            let mob = mguard.get(&mount_eid)?;
            if !mob.kind.is_equine() || !mob.tamed {
                return None;
            }
            (
                mob.kind,
                mob.tamed,
                mob.has_chest,
                mob.saddle_equipped,
                mob.horse_armor_item,
            )
        };
        let _ = (tamed, kind);
        let cols = if has_chest { 5 } else { 0 };
        let chest_slots = self
            .mount_chests
            .read()
            .expect("mount_chests lock")
            .get(&mount_eid)
            .copied()
            .unwrap_or([ItemStack::EMPTY; 15]);
        let mut pguard = self.players.write().expect("players lock");
        let p = pguard.get_mut(&player_id)?;
        let cid = p.next_window_id;
        p.next_window_id = if p.next_window_id >= 100 {
            1
        } else {
            p.next_window_id + 1
        };
        p.container.container_id = cid;
        p.container.state_id = 1;
        p.container.block_pos = None;
        p.mount_screen_eid = Some(mount_eid);

        let mut slots = Vec::with_capacity(2 + cols as usize * 3 + 36);
        slots.push(if saddle {
            ItemStack::new(sky_data::generated_items::id::SADDLE, 1)
        } else {
            ItemStack::EMPTY
        });
        slots.push(if armor > 0 {
            ItemStack::new(armor, 1)
        } else {
            ItemStack::EMPTY
        });
        if has_chest {
            slots.extend_from_slice(&chest_slots);
        }
        slots.extend_from_slice(&p.inventory.main[9..36]);
        slots.extend_from_slice(&p.inventory.main[..9]);
        Some(MountScreenSnapshot {
            container_id: cid,
            state_id: 1,
            entity_id: mount_eid,
            columns: cols,
            slots,
        })
    }

    /// Executes `c2s::CONTAINER_CLICK` (`0x12`) inside an open Horse / Donkey / Mule inventory screen.
    /// Slot 0 = Saddle (`SADDLE` only), Slot 1 = Body/Horse Armor (`Horse` armor items only),
    /// Slots `2..2+cols*3` = Donkey/Mule chest (`15` slots when `has_chest`), followed by `27 + 9` player slots.
    pub fn apply_mount_click(
        &self,
        player_id: i32,
        container_id: i32,
        slot_num: i16,
        button_num: i8,
        mode: ClickMode,
    ) -> Option<(ContainerClickOutcome, Option<MountEquipmentUpdate>)> {
        let mount_eid = {
            let pguard = self.players.read().expect("players lock");
            let p = pguard.get(&player_id)?;
            if p.container.container_id != container_id {
                return None;
            }
            p.mount_screen_eid?
        };
        let (kind, has_chest, old_saddle, old_armor) = {
            let mguard = self.mobs.read().expect("mobs lock");
            let mob = mguard.get(&mount_eid)?;
            if !mob.kind.is_equine() || !mob.tamed {
                return None;
            }
            (
                mob.kind,
                mob.has_chest,
                mob.saddle_equipped,
                mob.horse_armor_item,
            )
        };
        let mut chest_slots = self
            .mount_chests
            .read()
            .expect("mount_chests lock")
            .get(&mount_eid)
            .copied()
            .unwrap_or([ItemStack::EMPTY; 15]);
        let mut saddle_slot = if old_saddle {
            ItemStack::new(sky_data::generated_items::id::SADDLE, 1)
        } else {
            ItemStack::EMPTY
        };
        let mut armor_slot = if old_armor > 0 {
            ItemStack::new(old_armor, 1)
        } else {
            ItemStack::EMPTY
        };

        let chest_len = if has_chest { 15usize } else { 0usize };
        let inv_start = 2 + chest_len;
        let total_slots = inv_start + 36;

        let is_valid_mount_item = |slot: usize, item: ItemStack| -> bool {
            if item.is_empty() {
                return true;
            }
            match slot {
                0 => item.item_id == sky_data::generated_items::id::SADDLE,
                1 => kind == MobKind::Horse && WorldMob::horse_armor_item_valid(item.item_id),
                _ => true,
            }
        };

        let mut drops = Vec::new();
        let (new_state_id, carried, snapshot) = {
            let mut pguard = self.players.write().expect("players lock");
            let p = pguard.get_mut(&player_id)?;
            if p.container.container_id != container_id || p.mount_screen_eid != Some(mount_eid) {
                return None;
            }
            p.container.state_id = p.container.state_id.wrapping_add(1).max(1);
            let new_state = p.container.state_id;

            let read_slot = |idx: usize,
                             p: &ConnectedPlayer,
                             s: ItemStack,
                             a: ItemStack,
                             c: &[ItemStack; 15]|
             -> ItemStack {
                if idx == 0 {
                    s
                } else if idx == 1 {
                    a
                } else if idx < inv_start {
                    c[idx - 2]
                } else if idx < inv_start + 27 {
                    p.inventory.main[idx - inv_start + 9]
                } else if idx < total_slots {
                    p.inventory.main[idx - inv_start - 27]
                } else {
                    ItemStack::EMPTY
                }
            };
            let write_slot = |idx: usize,
                              val: ItemStack,
                              p: &mut ConnectedPlayer,
                              s: &mut ItemStack,
                              a: &mut ItemStack,
                              c: &mut [ItemStack; 15]| {
                if idx == 0 {
                    *s = val;
                } else if idx == 1 {
                    *a = val;
                } else if idx < inv_start {
                    c[idx - 2] = val;
                } else if idx < inv_start + 27 {
                    p.inventory.main[idx - inv_start + 9] = val;
                } else if idx < total_slots {
                    p.inventory.main[idx - inv_start - 27] = val;
                }
            };

            if slot_num == -999 {
                if !p.container.carried.is_empty() && matches!(mode, ClickMode::Pickup) {
                    if button_num == 0 {
                        drops.push(p.container.carried);
                        p.container.carried = ItemStack::EMPTY;
                    } else if button_num == 1 {
                        let mut one = p.container.carried;
                        one.count = 1;
                        drops.push(one);
                        if p.container.carried.count <= 1 {
                            p.container.carried = ItemStack::EMPTY;
                        } else {
                            p.container.carried.count -= 1;
                        }
                    }
                }
            } else if slot_num >= 0 && (slot_num as usize) < total_slots {
                let sidx = slot_num as usize;
                let existing = read_slot(sidx, p, saddle_slot, armor_slot, &chest_slots);
                match mode {
                    ClickMode::Pickup => {
                        let max_slot_stack = if sidx < 2 { 1 } else { 64 };
                        if p.container.carried.is_empty() {
                            if !existing.is_empty() {
                                if button_num == 0 {
                                    p.container.carried = existing;
                                    write_slot(
                                        sidx,
                                        ItemStack::EMPTY,
                                        p,
                                        &mut saddle_slot,
                                        &mut armor_slot,
                                        &mut chest_slots,
                                    );
                                } else if button_num == 1 {
                                    let take = existing.count.div_ceil(2);
                                    let mut taken = existing;
                                    taken.count = take;
                                    p.container.carried = taken;
                                    let mut rem = existing;
                                    rem.count -= take;
                                    if rem.count == 0 {
                                        rem = ItemStack::EMPTY;
                                    }
                                    write_slot(
                                        sidx,
                                        rem,
                                        p,
                                        &mut saddle_slot,
                                        &mut armor_slot,
                                        &mut chest_slots,
                                    );
                                }
                            }
                        } else if is_valid_mount_item(sidx, p.container.carried) {
                            let place = if button_num == 1 {
                                1
                            } else {
                                p.container.carried.count
                            };
                            if existing.is_empty() {
                                let amt = place.min(max_slot_stack).min(p.container.carried.count);
                                if amt > 0 {
                                    let mut placed = p.container.carried;
                                    placed.count = amt;
                                    write_slot(
                                        sidx,
                                        placed,
                                        p,
                                        &mut saddle_slot,
                                        &mut armor_slot,
                                        &mut chest_slots,
                                    );
                                    if p.container.carried.count <= amt {
                                        p.container.carried = ItemStack::EMPTY;
                                    } else {
                                        p.container.carried.count -= amt;
                                    }
                                }
                            } else if existing.can_stack_with(&p.container.carried) && sidx >= 2 {
                                let space = existing
                                    .max_stack_size()
                                    .saturating_sub(existing.count)
                                    .min(place);
                                if space > 0 {
                                    let mut merged = existing;
                                    merged.count += space;
                                    write_slot(
                                        sidx,
                                        merged,
                                        p,
                                        &mut saddle_slot,
                                        &mut armor_slot,
                                        &mut chest_slots,
                                    );
                                    if p.container.carried.count <= space {
                                        p.container.carried = ItemStack::EMPTY;
                                    } else {
                                        p.container.carried.count -= space;
                                    }
                                }
                            } else if button_num == 0
                                && (sidx >= 2 || p.container.carried.count == 1)
                            {
                                let prev = existing;
                                write_slot(
                                    sidx,
                                    p.container.carried,
                                    p,
                                    &mut saddle_slot,
                                    &mut armor_slot,
                                    &mut chest_slots,
                                );
                                p.container.carried = prev;
                            }
                        }
                    }
                    ClickMode::QuickMove => {
                        if !existing.is_empty() {
                            if sidx < inv_start {
                                let rem = p.inventory.insert(existing);
                                write_slot(
                                    sidx,
                                    rem,
                                    p,
                                    &mut saddle_slot,
                                    &mut armor_slot,
                                    &mut chest_slots,
                                );
                            } else if existing.item_id == sky_data::generated_items::id::SADDLE
                                && saddle_slot.is_empty()
                            {
                                saddle_slot = ItemStack::new(existing.item_id, 1);
                                let mut rem = existing;
                                rem.count -= 1;
                                if rem.count == 0 {
                                    rem = ItemStack::EMPTY;
                                }
                                write_slot(
                                    sidx,
                                    rem,
                                    p,
                                    &mut saddle_slot,
                                    &mut armor_slot,
                                    &mut chest_slots,
                                );
                            } else if kind == MobKind::Horse
                                && WorldMob::horse_armor_item_valid(existing.item_id)
                                && armor_slot.is_empty()
                            {
                                armor_slot = ItemStack::new(existing.item_id, 1);
                                let mut rem = existing;
                                rem.count -= 1;
                                if rem.count == 0 {
                                    rem = ItemStack::EMPTY;
                                }
                                write_slot(
                                    sidx,
                                    rem,
                                    p,
                                    &mut saddle_slot,
                                    &mut armor_slot,
                                    &mut chest_slots,
                                );
                            } else if has_chest {
                                let mut rem = existing;
                                for cslot in &mut chest_slots {
                                    if cslot.is_empty() {
                                        *cslot = rem;
                                        rem = ItemStack::EMPTY;
                                        break;
                                    } else if cslot.can_stack_with(&rem) {
                                        let space =
                                            cslot.max_stack_size().saturating_sub(cslot.count);
                                        let mv = space.min(rem.count);
                                        if mv > 0 {
                                            cslot.count += mv;
                                            rem.count -= mv;
                                            if rem.count == 0 {
                                                rem = ItemStack::EMPTY;
                                                break;
                                            }
                                        }
                                    }
                                }
                                write_slot(
                                    sidx,
                                    rem,
                                    p,
                                    &mut saddle_slot,
                                    &mut armor_slot,
                                    &mut chest_slots,
                                );
                            }
                        }
                    }
                    ClickMode::Throw => {
                        if !existing.is_empty() {
                            if button_num == 1 {
                                drops.push(existing);
                                write_slot(
                                    sidx,
                                    ItemStack::EMPTY,
                                    p,
                                    &mut saddle_slot,
                                    &mut armor_slot,
                                    &mut chest_slots,
                                );
                            } else {
                                let mut one = existing;
                                one.count = 1;
                                drops.push(one);
                                let mut rem = existing;
                                rem.count -= 1;
                                if rem.count == 0 {
                                    rem = ItemStack::EMPTY;
                                }
                                write_slot(
                                    sidx,
                                    rem,
                                    p,
                                    &mut saddle_slot,
                                    &mut armor_slot,
                                    &mut chest_slots,
                                );
                            }
                        }
                    }
                    ClickMode::Swap if (0..9).contains(&button_num) => {
                        let hotbar_slot = inv_start + 27 + button_num as usize;
                        let hb = p.inventory.main[button_num as usize];
                        if is_valid_mount_item(sidx, hb) && (sidx >= 2 || hb.count <= 1) {
                            write_slot(
                                sidx,
                                hb,
                                p,
                                &mut saddle_slot,
                                &mut armor_slot,
                                &mut chest_slots,
                            );
                            write_slot(
                                hotbar_slot,
                                existing,
                                p,
                                &mut saddle_slot,
                                &mut armor_slot,
                                &mut chest_slots,
                            );
                        }
                    }
                    _ => {}
                }
            }

            let mut snap = Vec::with_capacity(total_slots);
            for i in 0..total_slots {
                snap.push(read_slot(i, p, saddle_slot, armor_slot, &chest_slots));
            }
            (new_state, p.container.carried, snap)
        };

        let new_saddle =
            !saddle_slot.is_empty() && saddle_slot.item_id == sky_data::generated_items::id::SADDLE;
        let new_armor = if !armor_slot.is_empty()
            && kind == MobKind::Horse
            && WorldMob::horse_armor_item_valid(armor_slot.item_id)
        {
            armor_slot.item_id
        } else {
            0
        };
        if has_chest {
            self.mount_chests
                .write()
                .expect("mount_chests lock")
                .insert(mount_eid, chest_slots);
        }
        let equip_changed = new_saddle != old_saddle || new_armor != old_armor;
        if equip_changed {
            let mut mguard = self.mobs.write().expect("mobs lock");
            if let Some(mob) = mguard.get_mut(&mount_eid) {
                mob.saddle_equipped = new_saddle;
                mob.horse_armor_item = new_armor;
            }
        }

        let equip_update = equip_changed.then_some((mount_eid, new_saddle, new_armor));
        Some((
            ContainerClickOutcome {
                state_id: new_state_id,
                slots: snapshot,
                carried,
                drops,
                extra_data: Vec::new(),
                xp_vitals: None,
                spawn_xp_orb: None,
                anvil_used: None,
                grindstone_used: None,
            },
            equip_update,
        ))
    }

    pub fn snapshot_xp_orbs(&self) -> Vec<WorldXpOrb> {
        self.xp_orbs
            .read()
            .expect("xp_orbs lock")
            .values()
            .cloned()
            .collect()
    }

    pub fn spawn_xp_orb(&self, entity_id: i32, pos: [f64; 3], xp_value: i32) -> WorldXpOrb {
        let now_tick = self.game_time.load(Ordering::Relaxed).max(0) as u64;
        let orb = WorldXpOrb::new(entity_id, pos, xp_value, now_tick);
        self.xp_orbs
            .write()
            .expect("xp_orbs lock")
            .insert(entity_id, orb.clone());
        orb
    }

    pub fn grant_player_xp(&self, entity_id: i32, points: i32) -> Option<(PlayerVitals, bool)> {
        let mut pguard = self.players.write().expect("players lock");
        let p = pguard.get_mut(&entity_id)?;
        let leveled = p.vitals.add_experience(points);
        Some((p.vitals, leveled))
    }

    pub fn spawn_mob(&self, entity_id: i32, kind: MobKind, pos: [f64; 3]) -> WorldMob {
        let mob = WorldMob::new(entity_id, kind, pos);
        self.mobs
            .write()
            .expect("mobs lock")
            .insert(entity_id, mob.clone());
        mob
    }

    pub fn spawn_item_drop(
        &self,
        entity_id: i32,
        item_id: u32,
        count: u8,
        pos: [f64; 3],
    ) -> WorldItemDrop {
        let now_tick = self.game_time.load(Ordering::Relaxed).max(0) as u64;
        let drop = WorldItemDrop::new(entity_id, item_id, count, pos, now_tick);
        self.item_drops
            .write()
            .expect("item_drops lock")
            .insert(entity_id, drop.clone());
        drop
    }

    pub fn add_player(&self, player: ConnectedPlayer) {
        self.players
            .write()
            .expect("players lock")
            .insert(player.entity_id, player);
    }

    pub fn update_player_transform(&self, entity_id: i32, pos: [f64; 3], yaw: f32, pitch: f32) {
        if let Some(p) = self
            .players
            .write()
            .expect("players lock")
            .get_mut(&entity_id)
        {
            p.position = pos;
            p.yaw_deg = yaw;
            p.pitch_deg = pitch;
        }
    }

    /// Updates player transform, sprint hunger exhaustion & fall distance;
    /// returns `Some((vitals, fall_dmg))` whenever `SET_HEALTH` should be synced!
    pub fn record_player_movement(
        &self,
        entity_id: i32,
        pos: [f64; 3],
        yaw: f32,
        pitch: f32,
        on_ground: bool,
    ) -> Option<(PlayerVitals, f32)> {
        let mut guard = self.players.write().expect("players lock");
        let p = guard.get_mut(&entity_id)?;
        let prev_pos = p.position;
        p.position = pos;
        p.yaw_deg = yaw;
        p.pitch_deg = pitch;
        p.on_ground = on_ground;

        let dx = pos[0] - prev_pos[0];
        let dz = pos[2] - prev_pos[2];
        let horiz = (dx * dx + dz * dz).sqrt();
        if on_ground && !p.sneaking && (0.01..8.0).contains(&horiz) {
            p.step_distance += horiz;
        }
        let vulnerable = matches!(p.game_mode, GameMode::Survival | GameMode::Adventure);
        let mut hunger_changed = false;
        if vulnerable && p.sprinting && (0.01..8.0).contains(&horiz) {
            hunger_changed = p.vitals.add_exhaustion((horiz as f32) * 0.1);
        }

        let feet_x = pos[0].floor() as i32;
        let feet_y = pos[1].floor() as i32;
        let feet_z = pos[2].floor() as i32;
        let feet_st = self.get_block(feet_x, feet_y, feet_z);
        let on_ladder = generated_blocks::block_by_state_id(feet_st)
            .is_some_and(|b| b.name == "minecraft:ladder");
        let in_fluid = is_water_or_waterlogged(feet_st) || is_lava(feet_st);
        if on_ladder || in_fluid {
            p.vitals.fall_distance = 0.0;
            p.vitals.last_y = pos[1];
            return hunger_changed.then_some((p.vitals, 0.0));
        }
        let fall_epf = p.inventory.fall_protection_epf();
        let jump_red = p.effects.fall_distance_reduction();
        let slow_fall = p.effects.has_slow_falling();
        let dmg = p.vitals.update_movement_with_modifiers(
            pos[1], on_ground, vulnerable, fall_epf, jump_red, slow_fall,
        );
        (dmg > 0.0 || hunger_changed).then_some((p.vitals, dmg))
    }

    /// Consumes a full `1.8`-block stride on ground and returns the non-air supporting block state.
    pub fn take_step_sound_block(&self, entity_id: i32) -> Option<(u32, [f64; 3])> {
        let pos = {
            let mut guard = self.players.write().expect("players lock");
            let p = guard.get_mut(&entity_id)?;
            if !p.on_ground || p.step_distance < 1.8 {
                return None;
            }
            p.step_distance = (p.step_distance - 1.8).min(1.8);
            p.position
        };
        let bx = pos[0].floor() as i32;
        let by = (pos[1] - 0.1).floor() as i32;
        let bz = pos[2].floor() as i32;
        let st = self.get_block(bx, by, bz);
        (st != sky_world::generated_blocks::default_state::AIR
            && !is_water_or_waterlogged(st)
            && !is_lava(st))
        .then_some((st, pos))
    }

    pub fn mutate_player<R>(
        &self,
        entity_id: i32,
        f: impl FnOnce(&mut ConnectedPlayer) -> R,
    ) -> Option<R> {
        let mut guard = self.players.write().expect("players lock");
        guard.get_mut(&entity_id).map(f)
    }

    /// Opens a server-authoritative container window (`Crafting`, `Chest`, `Furnace`, `Smoker`, `BlastFurnace`).
    pub fn open_container_window(
        &self,
        entity_id: i32,
        menu: MenuKind,
        block_pos: (i32, i32, i32),
    ) -> Option<OpenedContainerSnapshot> {
        let paired_chests = if menu == MenuKind::Chest {
            let st = self.get_block(block_pos.0, block_pos.1, block_pos.2);
            sky_world::placement::paired_chest_positions(block_pos, st, &|x, y, z| {
                self.get_block(x, y, z)
            })
        } else {
            None
        };
        let (effective_menu, primary_pos, partner_pos) =
            if let Some((right_pos, left_pos)) = paired_chests {
                (MenuKind::DoubleChest, right_pos, Some(left_pos))
            } else {
                (menu, block_pos, None)
            };

        let bookshelves = if effective_menu == MenuKind::Enchantment {
            let bookshelf_state = generated_blocks::default_state_by_name("minecraft:bookshelf");
            count_bookshelves(primary_pos, |shelf, gap| {
                let s_st = self.get_block(shelf.0, shelf.1, shelf.2);
                let g_st = self.get_block(gap.0, gap.1, gap.2);
                bookshelf_state.is_some_and(|bs| s_st == bs) && generated_blocks::is_air_state(g_st)
            })
        } else {
            0
        };

        let mut pguard = self.players.write().expect("players lock");
        let p = pguard.get_mut(&entity_id)?;
        let cid = p.next_window_id.clamp(1, 100);
        p.next_window_id = if cid >= 100 { 1 } else { cid + 1 };
        let init_offers = if effective_menu == MenuKind::Enchantment {
            compute_enchant_offers(p.enchantment_seed, bookshelves, ItemStack::EMPTY)
        } else {
            EnchantingOffers::default()
        };
        p.container = OpenContainerState {
            container_id: cid,
            state_id: p.container.state_id.wrapping_add(1).max(1),
            menu: effective_menu,
            block_pos: Some(primary_pos),
            partner_pos,
            craft_grid: [ItemStack::EMPTY; 9],
            station_slots: [ItemStack::EMPTY; 3],
            anvil_rename: String::new(),
            anvil_cost: 0,
            anvil_right_consumed: 0,
            enchant_bookshelves: bookshelves,
            enchant_offers: init_offers,
            grindstone_xp_refund: 0,
            carried: ItemStack::EMPTY,
            drag_slots: Vec::new(),
            drag_button: 0,
        };
        let state_id = p.container.state_id;
        match effective_menu {
            MenuKind::DoubleChest => {
                let left_pos = partner_pos?;
                let mut cguard = self.chests.write().expect("chests lock");
                let right_slots = cguard.entry(primary_pos).or_default().slots;
                let left_slots = cguard.entry(left_pos).or_default().slots;
                let mut combined = [ItemStack::EMPTY; 54];
                combined[..27].copy_from_slice(&right_slots);
                combined[27..54].copy_from_slice(&left_slots);
                let view = WindowSlotView {
                    menu: effective_menu,
                    player_inv: &mut p.inventory,
                    container_slots: &mut combined,
                    craft_grid: &mut p.container.craft_grid,
                    carried: &mut p.container.carried,
                    drag_slots: &mut p.container.drag_slots,
                    drag_button: &mut p.container.drag_button,
                };
                Some(OpenedContainerSnapshot {
                    container_id: cid,
                    state_id,
                    menu: effective_menu,
                    slots: view.snapshot_all_slots(),
                    furnace_data: None,
                    extra_data: Vec::new(),
                })
            }
            MenuKind::Chest => {
                let mut cguard = self.chests.write().expect("chests lock");
                let chest = cguard.entry(primary_pos).or_default();
                let view = WindowSlotView {
                    menu: effective_menu,
                    player_inv: &mut p.inventory,
                    container_slots: &mut chest.slots,
                    craft_grid: &mut p.container.craft_grid,
                    carried: &mut p.container.carried,
                    drag_slots: &mut p.container.drag_slots,
                    drag_button: &mut p.container.drag_button,
                };
                Some(OpenedContainerSnapshot {
                    container_id: cid,
                    state_id,
                    menu: effective_menu,
                    slots: view.snapshot_all_slots(),
                    furnace_data: None,
                    extra_data: Vec::new(),
                })
            }
            MenuKind::Furnace | MenuKind::Smoker | MenuKind::BlastFurnace => {
                let mut fguard = self.furnaces.write().expect("furnaces lock");
                let furnace = fguard.entry(block_pos).or_default();
                let mut fslots = [furnace.input, furnace.fuel, furnace.output];
                let fdata = [
                    furnace.burn_ticks_left as i16,
                    furnace.burn_max_ticks as i16,
                    furnace.cook_progress_ticks as i16,
                    COOK_DURATION_TICKS as i16,
                ];
                let view = WindowSlotView {
                    menu,
                    player_inv: &mut p.inventory,
                    container_slots: &mut fslots,
                    craft_grid: &mut p.container.craft_grid,
                    carried: &mut p.container.carried,
                    drag_slots: &mut p.container.drag_slots,
                    drag_button: &mut p.container.drag_button,
                };
                Some(OpenedContainerSnapshot {
                    container_id: cid,
                    state_id,
                    menu,
                    slots: view.snapshot_all_slots(),
                    furnace_data: Some(fdata),
                    extra_data: Vec::new(),
                })
            }
            MenuKind::BrewingStand => {
                let mut bguard = self.brewing_stands.write().expect("brewing_stands lock");
                let stand = bguard.entry(block_pos).or_default();
                let mut bslots = stand.items;
                let bdata = [
                    stand.brew_time as i16,
                    stand.fuel as i16,
                    stand.total_brew_time as i16,
                    stand.total_fuel as i16,
                ];
                let view = WindowSlotView {
                    menu,
                    player_inv: &mut p.inventory,
                    container_slots: &mut bslots,
                    craft_grid: &mut p.container.craft_grid,
                    carried: &mut p.container.carried,
                    drag_slots: &mut p.container.drag_slots,
                    drag_button: &mut p.container.drag_button,
                };
                Some(OpenedContainerSnapshot {
                    container_id: cid,
                    state_id,
                    menu,
                    slots: view.snapshot_all_slots(),
                    furnace_data: Some(bdata),
                    extra_data: Vec::new(),
                })
            }
            MenuKind::Enchantment => {
                let extra = p.container.enchant_offers.to_data_slots().to_vec();
                let view = WindowSlotView {
                    menu,
                    player_inv: &mut p.inventory,
                    container_slots: &mut p.container.station_slots[..2],
                    craft_grid: &mut p.container.craft_grid,
                    carried: &mut p.container.carried,
                    drag_slots: &mut p.container.drag_slots,
                    drag_button: &mut p.container.drag_button,
                };
                Some(OpenedContainerSnapshot {
                    container_id: cid,
                    state_id,
                    menu,
                    slots: view.snapshot_all_slots(),
                    furnace_data: None,
                    extra_data: extra,
                })
            }
            MenuKind::Anvil | MenuKind::Grindstone => {
                let extra = if menu == MenuKind::Anvil {
                    vec![(0, 0)]
                } else {
                    Vec::new()
                };
                let view = WindowSlotView {
                    menu,
                    player_inv: &mut p.inventory,
                    container_slots: &mut p.container.station_slots[..3],
                    craft_grid: &mut p.container.craft_grid,
                    carried: &mut p.container.carried,
                    drag_slots: &mut p.container.drag_slots,
                    drag_button: &mut p.container.drag_button,
                };
                Some(OpenedContainerSnapshot {
                    container_id: cid,
                    state_id,
                    menu,
                    slots: view.snapshot_all_slots(),
                    furnace_data: None,
                    extra_data: extra,
                })
            }
            _ => {
                let view = WindowSlotView {
                    menu,
                    player_inv: &mut p.inventory,
                    container_slots: &mut [],
                    craft_grid: &mut p.container.craft_grid,
                    carried: &mut p.container.carried,
                    drag_slots: &mut p.container.drag_slots,
                    drag_button: &mut p.container.drag_button,
                };
                Some(OpenedContainerSnapshot {
                    container_id: cid,
                    state_id,
                    menu,
                    slots: view.snapshot_all_slots(),
                    furnace_data: None,
                    extra_data: Vec::new(),
                })
            }
        }
    }

    /// Executes `c2s::CONTAINER_CLICK` (`0x12`) with server-authoritative `state_id` tracking
    /// across Player, Crafting, Chest, DoubleChest, Furnace/Smoker/BlastFurnace, Enchantment, Anvil & Grindstone.
    pub fn apply_player_container_click(
        &self,
        entity_id: i32,
        container_id: i32,
        slot_num: i16,
        button_num: i8,
        mode: ClickMode,
    ) -> Option<ContainerClickOutcome> {
        let mut pguard = self.players.write().expect("players lock");
        let p = pguard.get_mut(&entity_id)?;
        if p.container.container_id != container_id {
            return None;
        }
        p.container.state_id = p.container.state_id.wrapping_add(1).max(1);
        let new_state_id = p.container.state_id;
        let menu = p.container.menu;
        let bpos = p.container.block_pos;
        let ppos = p.container.partner_pos;

        let mut extra_data: Vec<(i16, i16)> = Vec::new();
        let mut xp_vitals: Option<PlayerVitals> = None;
        let mut spawn_xp_orb: Option<([f64; 3], i32)> = None;
        let mut anvil_used: Option<((i32, i32, i32), Option<u32>)> = None;
        let mut grindstone_used: Option<(i32, i32, i32)> = None;

        // Special output slot take for Anvil (slot 2) & Grindstone (slot 2)
        let mut handled_station_output = false;
        let mut station_drops = Vec::new();
        if matches!(menu, MenuKind::Anvil | MenuKind::Grindstone)
            && slot_num == 2
            && matches!(
                mode,
                ClickMode::Pickup | ClickMode::QuickMove | ClickMode::Throw
            )
        {
            let out_item = p.container.station_slots[2];
            if !out_item.is_empty() {
                let creative = p.game_mode == GameMode::Creative;
                let can_afford = match menu {
                    MenuKind::Anvil => creative || p.vitals.xp_level >= p.container.anvil_cost,
                    MenuKind::Grindstone => true,
                    _ => false,
                };
                let can_take = match mode {
                    ClickMode::Pickup => p.container.carried.is_empty(),
                    ClickMode::QuickMove | ClickMode::Throw => true,
                    _ => false,
                };
                if can_afford && can_take {
                    let taken = match mode {
                        ClickMode::Pickup => {
                            p.container.carried = out_item;
                            true
                        }
                        ClickMode::QuickMove => {
                            let rem = p.inventory.insert(out_item);
                            rem.is_empty()
                        }
                        ClickMode::Throw => {
                            station_drops.push(out_item);
                            true
                        }
                        _ => false,
                    };
                    if taken {
                        handled_station_output = true;
                        if menu == MenuKind::Anvil {
                            if !creative {
                                p.vitals.deduct_levels(p.container.anvil_cost);
                                xp_vitals = Some(p.vitals);
                            }
                            p.container.station_slots[0] = ItemStack::EMPTY;
                            let consumed = p.container.anvil_right_consumed;
                            if consumed > 0 && !p.container.station_slots[1].is_empty() {
                                if p.container.station_slots[1].count <= consumed {
                                    p.container.station_slots[1] = ItemStack::EMPTY;
                                } else {
                                    p.container.station_slots[1].count -= consumed;
                                }
                            }
                            p.container.station_slots[2] = ItemStack::EMPTY;
                            p.container.anvil_rename.clear();
                            p.container.anvil_cost = 0;
                            p.container.anvil_right_consumed = 0;
                            if let Some(pos) = bpos {
                                // Vanilla 12% anvil degradation chance in Survival
                                let degrade_roll = (self.game_time.load(Ordering::Relaxed) as u64
                                    ^ (entity_id as u64 * 31))
                                    % 100;
                                let next_state =
                                    if !creative && degrade_roll < 12 {
                                        let cur_st = self.get_block(pos.0, pos.1, pos.2);
                                        let facing =
                                            generated_blocks::state_property(cur_st, "facing")
                                                .unwrap_or("north");
                                        match generated_blocks::block_by_state_id(cur_st)
                                            .map(|b| b.name)
                                        {
                                            Some("minecraft:anvil") => {
                                                generated_blocks::default_state_by_name(
                                                    "minecraft:chipped_anvil",
                                                )
                                                .and_then(|s| {
                                                    generated_blocks::with_state_property(
                                                        s, "facing", facing,
                                                    )
                                                })
                                            }
                                            Some("minecraft:chipped_anvil") => {
                                                generated_blocks::default_state_by_name(
                                                    "minecraft:damaged_anvil",
                                                )
                                                .and_then(|s| {
                                                    generated_blocks::with_state_property(
                                                        s, "facing", facing,
                                                    )
                                                })
                                            }
                                            Some("minecraft:damaged_anvil") => {
                                                Some(generated_blocks::default_state::AIR)
                                            }
                                            _ => None,
                                        }
                                    } else {
                                        None
                                    };
                                anvil_used = Some((pos, next_state));
                            }
                        } else if menu == MenuKind::Grindstone {
                            let refund = p.container.grindstone_xp_refund;
                            p.container.station_slots = [ItemStack::EMPTY; 3];
                            p.container.grindstone_xp_refund = 0;
                            if refund > 0 {
                                spawn_xp_orb = Some((
                                    [p.position[0], p.position[1] + 0.5, p.position[2]],
                                    refund,
                                ));
                            }
                            if let Some(pos) = bpos {
                                grindstone_used = Some(pos);
                            }
                        }
                    }
                } else {
                    handled_station_output = true;
                }
            } else {
                handled_station_output = true;
            }
        }

        let drops = if handled_station_output {
            station_drops
        } else {
            match menu {
                MenuKind::DoubleChest => {
                    let right_pos = bpos?;
                    let left_pos = ppos?;
                    let mut cguard = self.chests.write().expect("chests lock");
                    let mut combined = [ItemStack::EMPTY; 54];
                    combined[..27].copy_from_slice(&cguard.entry(right_pos).or_default().slots);
                    combined[27..54].copy_from_slice(&cguard.entry(left_pos).or_default().slots);
                    let drops = {
                        let mut view = WindowSlotView {
                            menu,
                            player_inv: &mut p.inventory,
                            container_slots: &mut combined,
                            craft_grid: &mut p.container.craft_grid,
                            carried: &mut p.container.carried,
                            drag_slots: &mut p.container.drag_slots,
                            drag_button: &mut p.container.drag_button,
                        };
                        view.apply_click(slot_num, button_num, mode)
                    };
                    cguard
                        .entry(right_pos)
                        .or_default()
                        .slots
                        .copy_from_slice(&combined[..27]);
                    cguard
                        .entry(left_pos)
                        .or_default()
                        .slots
                        .copy_from_slice(&combined[27..54]);
                    drops
                }
                MenuKind::Chest => {
                    let pos = bpos?;
                    let mut cguard = self.chests.write().expect("chests lock");
                    let chest = cguard.entry(pos).or_default();
                    let mut view = WindowSlotView {
                        menu,
                        player_inv: &mut p.inventory,
                        container_slots: &mut chest.slots,
                        craft_grid: &mut p.container.craft_grid,
                        carried: &mut p.container.carried,
                        drag_slots: &mut p.container.drag_slots,
                        drag_button: &mut p.container.drag_button,
                    };
                    view.apply_click(slot_num, button_num, mode)
                }
                MenuKind::Furnace | MenuKind::Smoker | MenuKind::BlastFurnace => {
                    let pos = bpos?;
                    let mut fguard = self.furnaces.write().expect("furnaces lock");
                    let furnace = fguard.entry(pos).or_default();
                    let mut fslots = [furnace.input, furnace.fuel, furnace.output];
                    let drops = {
                        let mut view = WindowSlotView {
                            menu,
                            player_inv: &mut p.inventory,
                            container_slots: &mut fslots,
                            craft_grid: &mut p.container.craft_grid,
                            carried: &mut p.container.carried,
                            drag_slots: &mut p.container.drag_slots,
                            drag_button: &mut p.container.drag_button,
                        };
                        view.apply_click(slot_num, button_num, mode)
                    };
                    furnace.input = fslots[0];
                    furnace.fuel = fslots[1];
                    furnace.output = fslots[2];
                    drops
                }
                MenuKind::BrewingStand => {
                    let pos = bpos?;
                    let mut bguard = self.brewing_stands.write().expect("brewing_stands lock");
                    let stand = bguard.entry(pos).or_default();
                    let mut bslots = stand.items;
                    let drops = {
                        let mut view = WindowSlotView {
                            menu,
                            player_inv: &mut p.inventory,
                            container_slots: &mut bslots,
                            craft_grid: &mut p.container.craft_grid,
                            carried: &mut p.container.carried,
                            drag_slots: &mut p.container.drag_slots,
                            drag_button: &mut p.container.drag_button,
                        };
                        view.apply_click(slot_num, button_num, mode)
                    };
                    stand.items = bslots;
                    extra_data.extend_from_slice(&[
                        (0, stand.brew_time as i16),
                        (1, stand.fuel as i16),
                        (2, stand.total_brew_time as i16),
                        (3, stand.total_fuel as i16),
                    ]);
                    drops
                }
                MenuKind::Enchantment => {
                    let mut view = WindowSlotView {
                        menu,
                        player_inv: &mut p.inventory,
                        container_slots: &mut p.container.station_slots[..2],
                        craft_grid: &mut p.container.craft_grid,
                        carried: &mut p.container.carried,
                        drag_slots: &mut p.container.drag_slots,
                        drag_button: &mut p.container.drag_button,
                    };
                    view.apply_click(slot_num, button_num, mode)
                }
                MenuKind::Anvil | MenuKind::Grindstone => {
                    let mut view = WindowSlotView {
                        menu,
                        player_inv: &mut p.inventory,
                        container_slots: &mut p.container.station_slots[..3],
                        craft_grid: &mut p.container.craft_grid,
                        carried: &mut p.container.carried,
                        drag_slots: &mut p.container.drag_slots,
                        drag_button: &mut p.container.drag_button,
                    };
                    view.apply_click(slot_num, button_num, mode)
                }
                _ => {
                    let mut view = WindowSlotView {
                        menu,
                        player_inv: &mut p.inventory,
                        container_slots: &mut [],
                        craft_grid: &mut p.container.craft_grid,
                        carried: &mut p.container.carried,
                        drag_slots: &mut p.container.drag_slots,
                        drag_button: &mut p.container.drag_button,
                    };
                    view.apply_click(slot_num, button_num, mode)
                }
            }
        };

        // Recompute Enchanting offers / Anvil preview / Grindstone preview after any slot change
        match menu {
            MenuKind::Enchantment => {
                p.container.enchant_offers = compute_enchant_offers(
                    p.enchantment_seed,
                    p.container.enchant_bookshelves,
                    p.container.station_slots[0],
                );
                extra_data.extend_from_slice(&p.container.enchant_offers.to_data_slots());
            }
            MenuKind::Anvil => {
                if let Some(res) = compute_anvil_output(
                    p.container.station_slots[0],
                    p.container.station_slots[1],
                    &p.container.anvil_rename,
                    p.game_mode == GameMode::Creative,
                ) {
                    p.container.station_slots[2] = res.output;
                    p.container.anvil_cost = res.xp_cost;
                    p.container.anvil_right_consumed = res.right_consumed;
                } else {
                    p.container.station_slots[2] = ItemStack::EMPTY;
                    p.container.anvil_cost = 0;
                    p.container.anvil_right_consumed = 0;
                }
                extra_data.push((0, p.container.anvil_cost as i16));
            }
            MenuKind::Grindstone => {
                if let Some(res) = compute_grindstone_output(
                    p.container.station_slots[0],
                    p.container.station_slots[1],
                ) {
                    p.container.station_slots[2] = res.output;
                    p.container.grindstone_xp_refund = res.xp_refund;
                } else {
                    p.container.station_slots[2] = ItemStack::EMPTY;
                    p.container.grindstone_xp_refund = 0;
                }
            }
            _ => {}
        }

        let snapshot = match menu {
            MenuKind::DoubleChest => {
                let right_pos = bpos?;
                let left_pos = ppos?;
                let mut cguard = self.chests.write().expect("chests lock");
                let mut combined = [ItemStack::EMPTY; 54];
                combined[..27].copy_from_slice(&cguard.entry(right_pos).or_default().slots);
                combined[27..54].copy_from_slice(&cguard.entry(left_pos).or_default().slots);
                WindowSlotView {
                    menu,
                    player_inv: &mut p.inventory,
                    container_slots: &mut combined,
                    craft_grid: &mut p.container.craft_grid,
                    carried: &mut p.container.carried,
                    drag_slots: &mut p.container.drag_slots,
                    drag_button: &mut p.container.drag_button,
                }
                .snapshot_all_slots()
            }
            MenuKind::Chest => {
                let pos = bpos?;
                let mut cguard = self.chests.write().expect("chests lock");
                let chest = cguard.entry(pos).or_default();
                WindowSlotView {
                    menu,
                    player_inv: &mut p.inventory,
                    container_slots: &mut chest.slots,
                    craft_grid: &mut p.container.craft_grid,
                    carried: &mut p.container.carried,
                    drag_slots: &mut p.container.drag_slots,
                    drag_button: &mut p.container.drag_button,
                }
                .snapshot_all_slots()
            }
            MenuKind::Furnace | MenuKind::Smoker | MenuKind::BlastFurnace => {
                let pos = bpos?;
                let mut fguard = self.furnaces.write().expect("furnaces lock");
                let furnace = fguard.entry(pos).or_default();
                let mut fslots = [furnace.input, furnace.fuel, furnace.output];
                WindowSlotView {
                    menu,
                    player_inv: &mut p.inventory,
                    container_slots: &mut fslots,
                    craft_grid: &mut p.container.craft_grid,
                    carried: &mut p.container.carried,
                    drag_slots: &mut p.container.drag_slots,
                    drag_button: &mut p.container.drag_button,
                }
                .snapshot_all_slots()
            }
            MenuKind::BrewingStand => {
                let pos = bpos?;
                let mut bguard = self.brewing_stands.write().expect("brewing_stands lock");
                let stand = bguard.entry(pos).or_default();
                let mut bslots = stand.items;
                WindowSlotView {
                    menu,
                    player_inv: &mut p.inventory,
                    container_slots: &mut bslots,
                    craft_grid: &mut p.container.craft_grid,
                    carried: &mut p.container.carried,
                    drag_slots: &mut p.container.drag_slots,
                    drag_button: &mut p.container.drag_button,
                }
                .snapshot_all_slots()
            }
            MenuKind::Enchantment => WindowSlotView {
                menu,
                player_inv: &mut p.inventory,
                container_slots: &mut p.container.station_slots[..2],
                craft_grid: &mut p.container.craft_grid,
                carried: &mut p.container.carried,
                drag_slots: &mut p.container.drag_slots,
                drag_button: &mut p.container.drag_button,
            }
            .snapshot_all_slots(),
            MenuKind::Anvil | MenuKind::Grindstone => WindowSlotView {
                menu,
                player_inv: &mut p.inventory,
                container_slots: &mut p.container.station_slots[..3],
                craft_grid: &mut p.container.craft_grid,
                carried: &mut p.container.carried,
                drag_slots: &mut p.container.drag_slots,
                drag_button: &mut p.container.drag_button,
            }
            .snapshot_all_slots(),
            _ => WindowSlotView {
                menu,
                player_inv: &mut p.inventory,
                container_slots: &mut [],
                craft_grid: &mut p.container.craft_grid,
                carried: &mut p.container.carried,
                drag_slots: &mut p.container.drag_slots,
                drag_button: &mut p.container.drag_button,
            }
            .snapshot_all_slots(),
        };

        Some(ContainerClickOutcome {
            state_id: new_state_id,
            slots: snapshot,
            carried: p.container.carried,
            drops,
            extra_data,
            xp_vitals,
            spawn_xp_orb,
            anvil_used,
            grindstone_used,
        })
    }

    /// Handles `c2s::CONTAINER_BUTTON_CLICK` (`0x11`) on an open Enchanting Table (`button_id = 0..=2`).
    pub fn apply_enchant_button_click(
        &self,
        entity_id: i32,
        container_id: i32,
        button_id: i32,
    ) -> Option<EnchantButtonOutcome> {
        if !(0..3).contains(&button_id) {
            return None;
        }
        let slot = button_id as usize;
        let mut pguard = self.players.write().expect("players lock");
        let p = pguard.get_mut(&entity_id)?;
        if p.container.container_id != container_id || p.container.menu != MenuKind::Enchantment {
            return None;
        }
        let cost = i32::from(p.container.enchant_offers.costs[slot]);
        let lapis_cost = (slot as u8) + 1;
        let creative = p.game_mode == GameMode::Creative;
        let target = p.container.station_slots[0];
        let lapis = p.container.station_slots[1];
        if cost <= 0 || target.is_empty() || target.has_enchantments() {
            return None;
        }
        if !creative {
            if p.vitals.xp_level < cost {
                return None;
            }
            if lapis.item_id != sky_data::generated_items::id::LAPIS_LAZULI
                || lapis.count < lapis_cost
            {
                return None;
            }
        }
        let rolled = roll_enchantments_for_slot(p.enchantment_seed, slot, cost, target);
        if rolled.is_empty() {
            return None;
        }

        let mut enchanted = if target.item_id == sky_data::generated_items::id::BOOK {
            ItemStack::new(sky_data::generated_items::id::ENCHANTED_BOOK, 1)
        } else {
            target
        };
        for (eid, lvl) in rolled {
            enchanted.add_enchantment(eid, lvl);
        }
        p.container.station_slots[0] = enchanted;

        if !creative {
            p.vitals.deduct_levels(i32::from(lapis_cost));
            if p.container.station_slots[1].count <= lapis_cost {
                p.container.station_slots[1] = ItemStack::EMPTY;
            } else {
                p.container.station_slots[1].count -= lapis_cost;
            }
        }

        // Rotate deterministic player enchantment seed
        p.enchantment_seed = p
            .enchantment_seed
            .wrapping_mul(1_664_525)
            .wrapping_add(1_013_904_223);
        p.container.enchant_offers = compute_enchant_offers(
            p.enchantment_seed,
            p.container.enchant_bookshelves,
            p.container.station_slots[0],
        );
        p.container.state_id = p.container.state_id.wrapping_add(1).max(1);
        let state_id = p.container.state_id;
        let extra_data = p.container.enchant_offers.to_data_slots().to_vec();
        let table_pos = p.container.block_pos.unwrap_or((0, 0, 0));
        let vitals = p.vitals;
        let carried = p.container.carried;
        let slots = WindowSlotView {
            menu: MenuKind::Enchantment,
            player_inv: &mut p.inventory,
            container_slots: &mut p.container.station_slots[..2],
            craft_grid: &mut p.container.craft_grid,
            carried: &mut p.container.carried,
            drag_slots: &mut p.container.drag_slots,
            drag_button: &mut p.container.drag_button,
        }
        .snapshot_all_slots();

        Some(EnchantButtonOutcome {
            container_id,
            state_id,
            slots,
            carried,
            extra_data,
            vitals,
            table_pos,
        })
    }

    /// Handles `c2s::RENAME_ITEM` (`0x31`) while an Anvil window is open.
    pub fn apply_anvil_rename(&self, entity_id: i32, raw_name: &str) -> Option<AnvilRenameOutcome> {
        let mut pguard = self.players.write().expect("players lock");
        let p = pguard.get_mut(&entity_id)?;
        if p.container.menu != MenuKind::Anvil {
            return None;
        }
        let clean: String = raw_name
            .chars()
            .filter(|c| !c.is_control() && *c != '§')
            .take(50)
            .collect();
        p.container.anvil_rename = clean;
        if let Some(res) = compute_anvil_output(
            p.container.station_slots[0],
            p.container.station_slots[1],
            &p.container.anvil_rename,
            p.game_mode == GameMode::Creative,
        ) {
            p.container.station_slots[2] = res.output;
            p.container.anvil_cost = res.xp_cost;
            p.container.anvil_right_consumed = res.right_consumed;
        } else {
            p.container.station_slots[2] = ItemStack::EMPTY;
            p.container.anvil_cost = 0;
            p.container.anvil_right_consumed = 0;
        }
        p.container.state_id = p.container.state_id.wrapping_add(1).max(1);
        Some(AnvilRenameOutcome {
            container_id: p.container.container_id,
            state_id: p.container.state_id,
            output_slot: p.container.station_slots[2],
            cost: p.container.anvil_cost as i16,
        })
    }

    /// Handles right-clicking a mob or vehicle (`c2s::INTERACT = 0x1A`).
    pub fn interact_mob(
        &self,
        player_id: i32,
        target_eid: i32,
        secondary: bool,
        rng_seed: u64,
    ) -> Option<MobInteractOutcome> {
        let (held, sel_slot, creative, ppos) = {
            let pguard = self.players.read().expect("players lock");
            let p = pguard.get(&player_id)?;
            (
                p.inventory.held_stack(),
                p.inventory.selected_hotbar.min(8),
                p.game_mode == GameMode::Creative,
                p.position,
            )
        };

        // 0. Check Boats / Minecarts first
        {
            let mut vguard = self.vehicles.write().expect("vehicles lock");
            if let Some(veh) = vguard.get_mut(&target_eid) {
                let d2 = (ppos[0] - veh.position[0]).powi(2)
                    + (ppos[1] - veh.position[1]).powi(2)
                    + (ppos[2] - veh.position[2]).powi(2);
                if d2 <= 6.5 * 6.5 && veh.add_passenger(player_id) {
                    let passengers = veh.passengers.clone();
                    let vpos = veh.position;
                    let vyaw = veh.yaw_deg;
                    drop(vguard);
                    if let Some(p) = self
                        .players
                        .write()
                        .expect("players lock")
                        .get_mut(&player_id)
                    {
                        p.riding_entity_id = Some(target_eid);
                        p.position = [vpos[0], vpos[1] + 0.35, vpos[2]];
                    }
                    return Some(MobInteractOutcome::MountedEntity {
                        vehicle_id: target_eid,
                        passengers,
                        pos: vpos,
                        yaw: vyaw,
                    });
                }
                return None;
            }
        }

        let mut mguard = self.mobs.write().expect("mobs lock");
        let mob = mguard.get_mut(&target_eid)?;
        let dist_sq = (ppos[0] - mob.position[0]).powi(2)
            + (ppos[1] - mob.position[1]).powi(2)
            + (ppos[2] - mob.position[2]).powi(2);
        if dist_sq > 6.5 * 6.5 {
            return None;
        }

        // 1. Lead attach/detach on passive or equine mobs
        if held.item_id == sky_data::generated_items::id::LEAD && !mob.kind.is_hostile() {
            if mob.leash_holder_eid == Some(player_id) {
                mob.leash_holder_eid = None;
                return Some(MobInteractOutcome::LeashedMob {
                    mob_id: target_eid,
                    holder_eid: 0,
                    updated_held: None,
                });
            }
            mob.leash_holder_eid = Some(player_id);
            drop(mguard);
            let mut updated_held = None;
            if !creative {
                let mut pguard = self.players.write().expect("players lock");
                if let Some(p) = pguard.get_mut(&player_id) {
                    let after = p
                        .inventory
                        .consume_slot(sel_slot, 1)
                        .unwrap_or(p.inventory.main[sel_slot]);
                    updated_held = Some((sel_slot, after));
                }
            }
            return Some(MobInteractOutcome::LeashedMob {
                mob_id: target_eid,
                holder_eid: player_id,
                updated_held,
            });
        }
        if held.is_empty() && mob.leash_holder_eid == Some(player_id) && !mob.kind.is_equine() {
            mob.leash_holder_eid = None;
            return Some(MobInteractOutcome::LeashedMob {
                mob_id: target_eid,
                holder_eid: 0,
                updated_held: None,
            });
        }

        // 2. Equine interactions (Horse, Donkey, Mule): feed/tame, saddle, horse_armor, chest, mount/inventory
        if mob.kind.is_equine() {
            if secondary && mob.tamed {
                return Some(MobInteractOutcome::OpenMountInventory {
                    mount_eid: target_eid,
                });
            }
            if !held.is_empty() {
                if mob.tamed
                    && held.item_id == sky_data::generated_items::id::SADDLE
                    && !mob.saddle_equipped
                {
                    mob.saddle_equipped = true;
                    let (kind, variant, tamed, has_chest, armor) = (
                        mob.kind,
                        mob.horse_variant,
                        mob.tamed,
                        mob.kind.is_chested_equine().then_some(mob.has_chest),
                        mob.horse_armor_item,
                    );
                    drop(mguard);
                    let mut pguard = self.players.write().expect("players lock");
                    let p = pguard.get_mut(&player_id)?;
                    let updated = if creative {
                        p.inventory.main[sel_slot]
                    } else {
                        p.inventory
                            .consume_slot(sel_slot, 1)
                            .unwrap_or(ItemStack::EMPTY)
                    };
                    return Some(MobInteractOutcome::EquippedMount {
                        mob_id: target_eid,
                        kind,
                        variant,
                        tamed,
                        has_chest,
                        saddle: true,
                        armor_item: armor,
                        updated_held: (sel_slot, updated),
                    });
                }
                if mob.tamed
                    && mob.kind == MobKind::Horse
                    && WorldMob::horse_armor_item_valid(held.item_id)
                {
                    mob.horse_armor_item = held.item_id;
                    let (variant, tamed, saddle, armor) = (
                        mob.horse_variant,
                        mob.tamed,
                        mob.saddle_equipped,
                        mob.horse_armor_item,
                    );
                    drop(mguard);
                    let mut pguard = self.players.write().expect("players lock");
                    let p = pguard.get_mut(&player_id)?;
                    let updated = if creative {
                        p.inventory.main[sel_slot]
                    } else {
                        p.inventory
                            .consume_slot(sel_slot, 1)
                            .unwrap_or(ItemStack::EMPTY)
                    };
                    return Some(MobInteractOutcome::EquippedMount {
                        mob_id: target_eid,
                        kind: MobKind::Horse,
                        variant,
                        tamed,
                        has_chest: None,
                        saddle,
                        armor_item: armor,
                        updated_held: (sel_slot, updated),
                    });
                }
                if mob.tamed
                    && mob.kind.is_chested_equine()
                    && held.item_id == sky_data::generated_items::id::CHEST
                    && !mob.has_chest
                {
                    mob.has_chest = true;
                    let (kind, tamed, saddle) = (mob.kind, mob.tamed, mob.saddle_equipped);
                    drop(mguard);
                    let mut pguard = self.players.write().expect("players lock");
                    let p = pguard.get_mut(&player_id)?;
                    let updated = if creative {
                        p.inventory.main[sel_slot]
                    } else {
                        p.inventory
                            .consume_slot(sel_slot, 1)
                            .unwrap_or(ItemStack::EMPTY)
                    };
                    return Some(MobInteractOutcome::EquippedMount {
                        mob_id: target_eid,
                        kind,
                        variant: 0,
                        tamed,
                        has_chest: Some(true),
                        saddle,
                        armor_item: 0,
                        updated_held: (sel_slot, updated),
                    });
                }
                if mob.try_feed_equine(held.item_id) {
                    if mob.tamed {
                        let _ = mob.try_feed_breeding_food(held.item_id);
                    }
                    let (kind, variant, tamed, has_chest) = (
                        mob.kind,
                        mob.horse_variant,
                        mob.tamed,
                        mob.kind.is_chested_equine().then_some(mob.has_chest),
                    );
                    drop(mguard);
                    let mut pguard = self.players.write().expect("players lock");
                    let p = pguard.get_mut(&player_id)?;
                    let updated = if creative {
                        p.inventory.main[sel_slot]
                    } else {
                        p.inventory
                            .consume_slot(sel_slot, 1)
                            .unwrap_or(p.inventory.main[sel_slot])
                    };
                    return Some(MobInteractOutcome::TamedEquine {
                        mob_id: target_eid,
                        kind,
                        variant,
                        tamed,
                        has_chest,
                        updated_held: Some((sel_slot, updated)),
                    });
                }
            }
            if !mob.is_baby && mob.rider_entity_id.is_none() {
                mob.rider_entity_id = Some(player_id);
                let _newly_tamed = mob.try_tame_step(35);
                let mpos = mob.position;
                let myaw = mob.yaw_deg;
                drop(mguard);
                if let Some(p) = self
                    .players
                    .write()
                    .expect("players lock")
                    .get_mut(&player_id)
                {
                    p.riding_entity_id = Some(target_eid);
                    p.position = [mpos[0], mpos[1] + 1.0, mpos[2]];
                }
                return Some(MobInteractOutcome::MountedEntity {
                    vehicle_id: target_eid,
                    passengers: vec![player_id],
                    pos: mpos,
                    yaw: myaw,
                });
            }
        }

        if held.is_empty() {
            return None;
        }

        // 3. Shears on Sheep
        if held.item_id == sky_data::generated_items::id::SHEARS
            && let Some(wool_count) = mob.try_shear(rng_seed)
        {
            let mob_pos = mob.position;
            drop(mguard);
            let updated_held = if !creative {
                let mut pguard = self.players.write().expect("players lock");
                pguard
                    .get_mut(&player_id)
                    .and_then(|p| {
                        p.inventory
                            .damage_held_item_with_roll(1, (rng_seed % 100) as u8)
                    })
                    .map(|(s, st, _)| (s, st))
            } else {
                None
            };
            return Some(MobInteractOutcome::ShearedSheep {
                mob_id: target_eid,
                mob_pos,
                wool_count,
                updated_held,
            });
        }

        // 4. Breeding food on Cow / Sheep / Pig / Chicken
        let was_baby = mob.is_baby;
        if let Some(entered_love) = mob.try_feed_breeding_food(held.item_id) {
            let grew_up = was_baby && !mob.is_baby;
            let sheared_opt = (mob.kind == MobKind::Sheep).then_some(mob.sheared);
            drop(mguard);
            let mut pguard = self.players.write().expect("players lock");
            let p = pguard.get_mut(&player_id)?;
            let updated = if creative {
                p.inventory.main[sel_slot]
            } else {
                p.inventory
                    .consume_slot(sel_slot, 1)
                    .unwrap_or(p.inventory.main[sel_slot])
            };
            return if entered_love {
                Some(MobInteractOutcome::EnteredLove {
                    mob_id: target_eid,
                    updated_held: (sel_slot, updated),
                })
            } else {
                Some(MobInteractOutcome::FedBaby {
                    mob_id: target_eid,
                    grew_up,
                    sheared_opt,
                    updated_held: (sel_slot, updated),
                })
            };
        }

        None
    }

    /// Closes any open container window (`c2s::CONTAINER_CLOSE`), returning craft-grid / station / cursor items
    /// to player inventory (and returning any overflow items to drop in the world).
    pub fn close_player_container(
        &self,
        entity_id: i32,
    ) -> (Vec<ItemStack>, Option<PlayerInventory>) {
        let mut pguard = self.players.write().expect("players lock");
        let Some(p) = pguard.get_mut(&entity_id) else {
            return (Vec::new(), None);
        };
        p.mount_screen_eid = None;
        let mut overflow = Vec::new();
        for st in &mut p.container.craft_grid {
            if !st.is_empty() {
                let rem = p.inventory.insert(*st);
                if !rem.is_empty() {
                    overflow.push(rem);
                }
                *st = ItemStack::EMPTY;
            }
        }
        // Return Enchanting / Anvil / Grindstone input slots (0..2; never slot 2 preview!)
        for st in &mut p.container.station_slots[..2] {
            if !st.is_empty() {
                let rem = p.inventory.insert(*st);
                if !rem.is_empty() {
                    overflow.push(rem);
                }
                *st = ItemStack::EMPTY;
            }
        }
        p.container.station_slots[2] = ItemStack::EMPTY;
        if !p.container.carried.is_empty() {
            let rem = p.inventory.insert(p.container.carried);
            if !rem.is_empty() {
                overflow.push(rem);
            }
            p.container.carried = ItemStack::EMPTY;
        }
        p.container.container_id = 0;
        p.container.menu = MenuKind::Player;
        p.container.block_pos = None;
        p.container.partner_pos = None;
        p.container.anvil_rename.clear();
        p.container.anvil_cost = 0;
        p.container.grindstone_xp_refund = 0;
        p.container.drag_slots.clear();
        (overflow, Some(p.inventory.clone()))
    }

    /// Applies melee damage & knockback against a `WorldMob`. Returns `(mob, hurt_yaw_deg, died)`.
    pub fn attack_mob(
        &self,
        mob_id: i32,
        attacker_pos: [f64; 3],
        damage: f32,
    ) -> Option<(WorldMob, f32, bool)> {
        let mut guard = self.mobs.write().expect("mobs lock");
        let mob = guard.get_mut(&mob_id)?;
        let (kb, hurt_yaw) = compute_melee_knockback(attacker_pos, mob.position, 0.55);
        mob.health = (mob.health - damage).max(0.0);
        let nx = mob.position[0] + kb[0];
        let nz = mob.position[2] + kb[2];
        let sy = (self
            .generator
            .surface_height(nx.floor() as i32, nz.floor() as i32)
            + 1) as f64;
        mob.position = [nx, sy, nz];
        let snapshot = mob.clone();
        let died = snapshot.health <= 0.0;
        if died {
            guard.remove(&mob_id);
        }
        Some((snapshot, hurt_yaw, died))
    }

    /// Applies melee PvP damage & knockback against an online player.
    /// Returns `(updated_victim, damage_dealt, hurt_yaw_deg)`.
    pub fn attack_player(
        &self,
        victim_id: i32,
        attacker_pos: [f64; 3],
        damage: f32,
    ) -> Option<(ConnectedPlayer, f32, f32)> {
        let mut guard = self.players.write().expect("players lock");
        let victim = guard.get_mut(&victim_id)?;
        if matches!(victim.game_mode, GameMode::Creative | GameMode::Spectator) {
            return None;
        }
        let shield_mult =
            if victim.inventory.held_stack().item_id == sky_data::generated_items::id::SHIELD {
                0.50
            } else {
                1.0
            };
        let eff_dmg = damage * shield_mult * victim.effects.damage_resistance_multiplier();
        let armor_pts = victim.inventory.total_armor_points();
        let epf = victim.inventory.total_protection_epf();
        let dealt = victim
            .vitals
            .apply_damage_with_armor_and_epf(eff_dmg, armor_pts, epf);
        if dealt <= 0.0 {
            return None;
        }
        let roll = (self.game_time.load(Ordering::Relaxed) as u8).wrapping_add(victim_id as u8);
        if shield_mult < 1.0 {
            let _ = victim.inventory.damage_held_item_with_roll(1, roll);
        }
        let _ = victim.inventory.damage_armor_pieces_with_roll(1, roll);
        let (kb, hurt_yaw) = compute_melee_knockback(attacker_pos, victim.position, 0.50);
        victim.position[0] += kb[0];
        victim.position[1] += kb[1];
        victim.position[2] += kb[2];
        Some((victim.clone(), dealt, hurt_yaw))
    }

    /// Steps mob wandering/pursuit AI, hostile zombie melee hits, floating item auto-pickup,
    /// and player natural health regeneration for one tick (`50 ms`).
    pub fn step_mobs_and_vitals(&self, tick_number: u64) -> WorldTickOutcome {
        let mut out = WorldTickOutcome::default();

        let (survival_targets, player_fluid_env, player_positions) = {
            let snapshots: Vec<(i32, [f64; 3], bool, GameMode, bool)> = {
                let pguard = self.players.read().expect("players lock");
                pguard
                    .values()
                    .map(|p| {
                        (
                            p.entity_id,
                            p.position,
                            p.sneaking,
                            p.game_mode,
                            p.vitals.is_dead(),
                        )
                    })
                    .collect()
            };
            let targets: Vec<(i32, [f64; 3])> = snapshots
                .iter()
                .filter(|(_, _, _, gm, dead)| *gm == GameMode::Survival && !*dead)
                .map(|&(eid, pos, _, _, _)| (eid, pos))
                .collect();
            let pos_map: HashMap<i32, [f64; 3]> = snapshots
                .iter()
                .map(|&(eid, pos, _, _, _)| (eid, pos))
                .collect();
            let raining = self.is_raining();
            let mut env_map: HashMap<i32, (bool, bool, bool, bool)> =
                HashMap::with_capacity(snapshots.len());
            for &(eid, pos, sneaking, _, _) in &snapshots {
                let bx = pos[0].floor() as i32;
                let bz = pos[2].floor() as i32;
                let feet_y = pos[1].floor() as i32;
                let waist_y = (pos[1] + 0.65).floor() as i32;
                let eye_h = if sneaking { 1.27 } else { 1.62 };
                let head_y = (pos[1] + eye_h).floor() as i32;

                let feet_st = self.get_block(bx, feet_y, bz);
                let waist_st = self.get_block(bx, waist_y, bz);
                let head_st = self.get_block(bx, head_y, bz);

                let head_in_water = is_water_or_waterlogged(head_st);
                let feet_in_water = is_water_or_waterlogged(feet_st)
                    || is_water_or_waterlogged(waist_st)
                    || (raining && !self.has_opaque_above(bx, head_y, bz));
                let in_lava = is_lava(feet_st) || is_lava(waist_st) || is_lava(head_st);
                let in_fire = is_fire(feet_st) || is_fire(waist_st);
                env_map.insert(eid, (head_in_water, feet_in_water, in_lava, in_fire));
            }
            (targets, env_map, pos_map)
        };

        // Tick active furnaces (smelting raw iron, sand, cobblestone, meats) & sync open viewers
        {
            let mut fguard = self.furnaces.write().expect("furnaces lock");
            let mut finished_positions = HashSet::new();
            for (&fpos, furnace) in fguard.iter_mut() {
                if furnace.tick_smelt_with_resolver(|input_id| {
                    sky_inventory::datapack::active_datapack()
                        .and_then(|dp| {
                            dp.match_smelting(sky_inventory::SmeltStationKind::Furnace, input_id)
                        })
                        .map(|(s, _, _)| s.item_id)
                }) {
                    finished_positions.insert(fpos);
                }
            }
            let pguard = self.players.read().expect("players lock");
            for p in pguard.values() {
                if matches!(
                    p.container.menu,
                    MenuKind::Furnace | MenuKind::Smoker | MenuKind::BlastFurnace
                ) && let Some(bpos) = p.container.block_pos
                    && let Some(f) = fguard.get(&bpos)
                    && (f.burn_ticks_left > 0
                        || f.cook_progress_ticks > 0
                        || finished_positions.contains(&bpos))
                {
                    out.furnace_updates.push(FurnaceSyncUpdate {
                        player_id: p.entity_id,
                        container_id: p.container.container_id,
                        state_id: p.container.state_id,
                        slots: [f.input, f.fuel, f.output],
                        data: [
                            f.burn_ticks_left as i16,
                            f.burn_max_ticks as i16,
                            f.cook_progress_ticks as i16,
                            COOK_DURATION_TICKS as i16,
                        ],
                    });
                }
            }
        }

        // Tick active Brewing Stands (400-tick brew & Blaze Powder fuel) & sync open viewers
        {
            let mut bguard = self.brewing_stands.write().expect("brewing_stands lock");
            let mut changed_positions = HashSet::new();
            for (&bpos, stand) in bguard.iter_mut() {
                let (prog_changed, _) = stand.tick_brew();
                if prog_changed {
                    changed_positions.insert(bpos);
                }
            }
            let pguard = self.players.read().expect("players lock");
            for p in pguard.values() {
                if p.container.menu == MenuKind::BrewingStand
                    && let Some(bpos) = p.container.block_pos
                    && let Some(stand) = bguard.get(&bpos)
                    && (stand.brew_time > 0 || changed_positions.contains(&bpos))
                {
                    out.brewing_updates.push(BrewingSyncUpdate {
                        player_id: p.entity_id,
                        container_id: p.container.container_id,
                        state_id: p.container.state_id,
                        slots: stand.items,
                        data: [
                            stand.brew_time as i16,
                            stand.fuel as i16,
                            stand.total_brew_time as i16,
                            stand.total_fuel as i16,
                        ],
                    });
                }
            }
        }

        let mut pending_hostile_strikes: Vec<(i32, [f64; 3], f32)> = Vec::new();
        {
            let mut mguard = self.mobs.write().expect("mobs lock");
            for mob in mguard.values_mut() {
                if mob.tick_life_timers() {
                    let sheared = (mob.kind == MobKind::Sheep).then_some(mob.sheared);
                    out.mob_meta_updates
                        .push((mob.entity_id, mob.is_baby, sheared));
                }
                let nearest = survival_targets.iter().copied().min_by(|(_, a), (_, b)| {
                    let da = (a[0] - mob.position[0]).powi(2) + (a[2] - mob.position[2]).powi(2);
                    let db = (b[0] - mob.position[0]).powi(2) + (b[2] - mob.position[2]).powi(2);
                    da.total_cmp(&db)
                });
                if mob.step_ai(tick_number, nearest.map(|(_, pos)| pos), |wx, wz| {
                    self.generator.surface_height(wx, wz)
                }) {
                    out.moved_mobs.push(mob.clone());
                }
                if let Some(holder_eid) = mob.leash_holder_eid
                    && let Some(&hpos) = player_positions.get(&holder_eid)
                {
                    let (pulled, snapped) = mob.step_leash_pull(hpos);
                    if snapped {
                        out.unleashed_mobs.push((mob.entity_id, mob.position));
                    } else if pulled {
                        out.moved_mobs.push(mob.clone());
                    }
                }
                if mob.kind.is_hostile()
                    && let Some((target_pid, ppos)) = nearest
                {
                    let d2 = (ppos[0] - mob.position[0]).powi(2)
                        + (ppos[1] - mob.position[1]).powi(2)
                        + (ppos[2] - mob.position[2]).powi(2);
                    if d2 <= 1.65 * 1.65 {
                        pending_hostile_strikes.push((
                            target_pid,
                            mob.position,
                            mob.kind.melee_damage(),
                        ));
                    }
                }
            }

            // Passive animal breeding: pair two same-kind adults in love within 4.5 blocks
            let love_candidates: Vec<(i32, MobKind, [f64; 3])> = mguard
                .values()
                .filter(|m| !m.is_baby && m.love_ticks > 0 && m.kind.is_breedable())
                .map(|m| (m.entity_id, m.kind, m.position))
                .collect();
            let mut paired = HashSet::new();
            for i in 0..love_candidates.len() {
                let (id_a, kind_a, pos_a) = love_candidates[i];
                if paired.contains(&id_a) {
                    continue;
                }
                for &(id_b, kind_b, pos_b) in &love_candidates[(i + 1)..] {
                    if kind_a != kind_b || paired.contains(&id_b) {
                        continue;
                    }
                    let d2 = (pos_a[0] - pos_b[0]).powi(2)
                        + (pos_a[1] - pos_b[1]).powi(2)
                        + (pos_a[2] - pos_b[2]).powi(2);
                    if d2 <= 4.5 * 4.5 {
                        paired.insert(id_a);
                        paired.insert(id_b);
                        if let Some(ma) = mguard.get_mut(&id_a) {
                            ma.love_ticks = 0;
                            ma.breed_cooldown = WorldMob::BREED_COOLDOWN_TICKS;
                        }
                        if let Some(mb) = mguard.get_mut(&id_b) {
                            mb.love_ticks = 0;
                            mb.breed_cooldown = WorldMob::BREED_COOLDOWN_TICKS;
                        }
                        let mid_pos = [
                            (pos_a[0] + pos_b[0]) * 0.5,
                            pos_a[1].max(pos_b[1]),
                            (pos_a[2] + pos_b[2]) * 0.5,
                        ];
                        let baby_id = 500_000
                            + ((tick_number as i32).wrapping_mul(17) ^ id_a ^ (id_b << 4)).abs()
                                % 400_000;
                        let baby = WorldMob::new_baby(baby_id, kind_a, mid_pos);
                        mguard.insert(baby_id, baby.clone());
                        out.spawned_babies.push(baby);
                        out.breed_xp_spawns.push((mid_pos, 3));
                        break;
                    }
                }
            }
        }

        // Apply hostile mob melee strikes, active status potion effects & natural survival regeneration
        {
            let diff = self.difficulty();
            let mut pguard = self.players.write().expect("players lock");
            if diff != Difficulty::Peaceful {
                for (pid, mpos, dmg) in pending_hostile_strikes {
                    if let Some(victim) = pguard.get_mut(&pid) {
                        let shield_mult = if victim.inventory.held_stack().item_id
                            == sky_data::generated_items::id::SHIELD
                        {
                            0.50
                        } else {
                            1.0
                        };
                        let eff_dmg =
                            dmg * shield_mult * victim.effects.damage_resistance_multiplier();
                        let armor_pts = victim.inventory.total_armor_points();
                        let epf = victim.inventory.total_protection_epf();
                        if victim
                            .vitals
                            .apply_damage_with_armor_and_epf(eff_dmg, armor_pts, epf)
                            > 0.0
                        {
                            let roll =
                                ((tick_number as u8).wrapping_add(victim.entity_id as u8)) % 100;
                            if shield_mult < 1.0
                                && let Some((slot, st, _)) =
                                    victim.inventory.damage_held_item_with_roll(1, roll)
                            {
                                out.slot_updates.push((victim.entity_id, slot, st));
                            }
                            for (slot, st, _) in
                                victim.inventory.damage_armor_pieces_with_roll(1, roll)
                            {
                                out.slot_updates.push((victim.entity_id, slot, st));
                            }
                            let (kb, hurt_yaw) =
                                compute_melee_knockback(mpos, victim.position, 0.35);
                            victim.position[0] += kb[0];
                            victim.position[2] += kb[2];
                            out.zombie_hits.push((victim.clone(), hurt_yaw));
                        }
                    }
                }
            }
            for p in pguard.values_mut() {
                if let Some(mining) = &mut p.active_mining {
                    mining.elapsed_ticks = mining.elapsed_ticks.saturating_add(1);
                    if mining.expected_ticks > 0 {
                        let prog = (mining.elapsed_ticks as f32) / (mining.expected_ticks as f32);
                        if let Some(stage) = crack_stage_from_progress(prog)
                            && mining.last_stage != Some(stage)
                        {
                            mining.last_stage = Some(stage);
                            out.crack_updates.push((p.entity_id, mining.pos, stage));
                        }
                    }
                }
                let was_invisible = p.effects.has_invisibility();
                let was_glowing = p.effects.has_glowing();
                let eff_out = p.effects.tick_detailed(tick_number);
                p.vitals.max_health = 20.0 + p.effects.health_boost_bonus();
                if p.vitals.health > p.vitals.max_health {
                    p.vitals.health = p.vitals.max_health;
                }
                if !p.effects.has_effect(effect_id::ABSORPTION) && p.vitals.absorption > 0.0 {
                    p.vitals.absorption = 0.0;
                }
                for eid in eff_out.expired {
                    out.expired_effects.push((p.entity_id, eid));
                }
                let inv_or_glow_changed = was_invisible != p.effects.has_invisibility()
                    || was_glowing != p.effects.has_glowing();
                let mut changed = false;
                if eff_out.heal_hp > 0.0 && p.vitals.heal_amount(eff_out.heal_hp) {
                    changed = true;
                }
                if eff_out.poison_damage > 0.0 && !p.vitals.is_dead() && p.vitals.health > 1.0 {
                    p.vitals.health = (p.vitals.health - eff_out.poison_damage).max(1.0);
                    changed = true;
                }
                if eff_out.wither_damage > 0.0 && !p.vitals.is_dead() {
                    p.vitals.health = (p.vitals.health - eff_out.wither_damage).max(0.0);
                    changed = true;
                }
                if eff_out.exhaustion_penalty > 0.0
                    && p.vitals.add_exhaustion(eff_out.exhaustion_penalty)
                {
                    changed = true;
                }
                if p.vitals.tick_natural(tick_number) {
                    changed = true;
                }
                let &(head_w, feet_w, in_lava, in_fire) = player_fluid_env
                    .get(&p.entity_id)
                    .unwrap_or(&(false, false, false, false));
                let vulnerable = matches!(p.game_mode, GameMode::Survival | GameMode::Adventure);
                let armor_pts = p.inventory.total_armor_points();
                let fire_res = p.effects.has_fire_resistance();
                let f_res = p.vitals.tick_fluids(
                    head_w && !p.effects.has_water_breathing(),
                    feet_w,
                    in_lava && !fire_res,
                    in_fire && !fire_res,
                    armor_pts,
                    vulnerable,
                );
                if fire_res && p.vitals.fire_ticks > 0 {
                    p.vitals.fire_ticks = 0;
                }
                if f_res.health_changed {
                    changed = true;
                }
                if f_res.hurt_by_fluid {
                    out.fluid_hurt_players.push((p.entity_id, p.vitals));
                }
                if f_res.air_changed || f_res.fire_changed || inv_or_glow_changed {
                    out.metadata_updates.push((
                        p.entity_id,
                        p.vitals.fire_ticks > 0,
                        p.sneaking,
                        p.sprinting,
                        p.effects.has_invisibility(),
                        p.effects.has_glowing(),
                        p.vitals.air_supply,
                    ));
                }
                if changed {
                    out.healed_players.push((p.entity_id, p.vitals));
                }
            }
        }

        // Step active 3D arrows (ballistic flight, block impact, mob/PvP hits, and shooter XP!)
        {
            let mut aguard = self.arrows.write().expect("arrows lock");
            let arrow_ids: Vec<i32> = aguard.keys().copied().collect();
            for aid in arrow_ids {
                let Some(mut arrow) = aguard.get(&aid).cloned() else {
                    continue;
                };
                arrow.step_flight();
                if arrow.is_expired() {
                    aguard.remove(&aid);
                    out.despawned_items.push(aid);
                    continue;
                }

                // Solid terrain impact check
                let st = self.get_block(
                    arrow.position[0].floor() as i32,
                    arrow.position[1].floor() as i32,
                    arrow.position[2].floor() as i32,
                );
                let passable = sky_world::placement::is_passable_state(st);
                if !passable {
                    aguard.remove(&aid);
                    out.despawned_items.push(aid);
                    continue;
                }

                // Check Overworld mob hit
                let hit_mob_id = {
                    let mguard = self.mobs.read().expect("mobs lock");
                    mguard
                        .values()
                        .find(|m| arrow.intersects_target(m.position, 0.42, 1.85))
                        .map(|m| m.entity_id)
                };
                if let Some(mid) = hit_mob_id {
                    aguard.remove(&aid);
                    out.despawned_items.push(aid);
                    if let Some((mob_snap, hyaw, died)) =
                        self.attack_mob(mid, arrow.prev_position, arrow.damage)
                    {
                        if let Some(pid) = arrow.potion_id {
                            for spec in potion_effects(pid) {
                                if spec.effect_id == effect_id::INSTANT_DAMAGE && !died {
                                    let bonus = 6.0 * (1 << spec.amplifier.min(2)) as f32;
                                    let _ = self.attack_mob(mid, arrow.position, bonus);
                                }
                            }
                        }
                        if died && !mob_snap.is_baby {
                            out.breed_xp_spawns
                                .push((mob_snap.position, mob_snap.kind.death_xp()));
                        }
                        out.arrow_hit_mobs.push((mob_snap, hyaw, died));
                    }
                    continue;
                }

                // Check PvP player hit
                let hit_pid = {
                    let pguard = self.players.read().expect("players lock");
                    pguard
                        .values()
                        .find(|p| {
                            p.entity_id != arrow.shooter_entity_id
                                && matches!(p.game_mode, GameMode::Survival | GameMode::Adventure)
                                && !p.vitals.is_dead()
                                && arrow.intersects_target(p.position, 0.35, 1.8)
                        })
                        .map(|p| p.entity_id)
                };
                if let Some(pid) = hit_pid {
                    aguard.remove(&aid);
                    out.despawned_items.push(aid);
                    if let Some((victim, _, hyaw)) =
                        self.attack_player(pid, arrow.prev_position, arrow.damage)
                    {
                        for (armor_idx, ast) in victim.inventory.armor.iter().enumerate() {
                            out.slot_updates
                                .push((victim.entity_id, 36 + armor_idx, *ast));
                        }
                        let v_slot = victim.inventory.selected_hotbar.min(8);
                        out.slot_updates.push((
                            victim.entity_id,
                            v_slot,
                            victim.inventory.main[v_slot],
                        ));
                        out.zombie_hits.push((victim, hyaw));
                    }
                    if let Some(pot_id) = arrow.potion_id {
                        let applied = self.apply_potion_to_player(pid, pot_id, 0.125);
                        for (eff_id, amp, dur) in applied.effects {
                            out.applied_effects.push((pid, eff_id, amp, dur));
                        }
                        if let Some(v) = applied.vitals_changed {
                            out.healed_players.push((pid, v));
                        }
                    }
                    continue;
                }

                out.moved_arrows.push(arrow.clone());
                aguard.insert(aid, arrow);
            }
        }

        // Step thrown splash & lingering potions
        {
            let mut tguard = self.thrown_potions.write().expect("thrown_potions lock");
            let t_ids: Vec<i32> = tguard.keys().copied().collect();
            for tid in t_ids {
                let Some(mut proj) = tguard.get(&tid).cloned() else {
                    continue;
                };
                proj.step_flight();
                let st = self.get_block(
                    proj.position[0].floor() as i32,
                    proj.position[1].floor() as i32,
                    proj.position[2].floor() as i32,
                );
                let hit_block = !sky_world::placement::is_passable_state(st);
                let hit_entity = {
                    let pguard = self.players.read().expect("players lock");
                    pguard.values().any(|p| {
                        (p.entity_id != proj.shooter_entity_id || proj.ticks_alive > 4)
                            && !p.vitals.is_dead()
                            && ((p.position[0] - proj.position[0]).powi(2)
                                + ((p.position[1] + 0.9) - proj.position[1]).powi(2)
                                + (p.position[2] - proj.position[2]).powi(2))
                                <= 0.65 * 0.65
                    })
                };
                if hit_block || hit_entity || proj.ticks_alive >= 100 {
                    tguard.remove(&tid);
                    let argb = potion_color(proj.potion_id);
                    out.despawned_items.push(tid);
                    out.potion_impacts.push((
                        tid,
                        proj.position,
                        proj.is_lingering,
                        proj.potion_id,
                        argb,
                    ));
                    if proj.is_lingering {
                        out.pending_clouds
                            .push((proj.position, proj.potion_id, argb));
                    } else {
                        let affected_ids: Vec<(i32, f32)> = {
                            let pguard = self.players.read().expect("players lock");
                            pguard
                                .values()
                                .filter(|p| {
                                    !p.vitals.is_dead() && p.game_mode != GameMode::Spectator
                                })
                                .filter_map(|p| {
                                    let dx = (p.position[0] - proj.position[0]).abs();
                                    let dy = ((p.position[1] + 0.9) - proj.position[1]).abs();
                                    let dz = (p.position[2] - proj.position[2]).abs();
                                    if dx <= 4.0 && dy <= 2.0 && dz <= 4.0 {
                                        let d = (dx * dx + dy * dy + dz * dz).sqrt();
                                        if d <= 4.0 {
                                            Some((
                                                p.entity_id,
                                                (1.0 - d / 4.0).clamp(0.25, 1.0) as f32,
                                            ))
                                        } else {
                                            None
                                        }
                                    } else {
                                        None
                                    }
                                })
                                .collect()
                        };
                        for (pid, scale) in affected_ids {
                            let applied = self.apply_potion_to_player(pid, proj.potion_id, scale);
                            for (eff_id, amp, dur) in applied.effects {
                                out.applied_effects.push((pid, eff_id, amp, dur));
                            }
                            if let Some(v) = applied.vitals_changed {
                                out.healed_players.push((pid, v));
                            }
                        }
                    }
                } else {
                    out.moved_potions.push(proj.clone());
                    tguard.insert(tid, proj);
                }
            }
        }

        // Step active lingering AreaEffectClouds (`radius`, periodic effects & despawn)
        {
            let mut cguard = self.area_clouds.write().expect("area_clouds lock");
            let c_ids: Vec<i32> = cguard.keys().copied().collect();
            for cid in c_ids {
                let Some(mut cloud) = cguard.get(&cid).cloned() else {
                    continue;
                };
                let can_apply = cloud.step_tick();
                if can_apply {
                    let inside: Vec<i32> = {
                        let pguard = self.players.read().expect("players lock");
                        let r2 = f64::from(cloud.radius) * f64::from(cloud.radius);
                        pguard
                            .values()
                            .filter(|p| !p.vitals.is_dead() && p.game_mode != GameMode::Spectator)
                            .filter(|p| {
                                let dx = p.position[0] - cloud.position[0];
                                let dz = p.position[2] - cloud.position[2];
                                let dy = (p.position[1] - cloud.position[1]).abs();
                                dx * dx + dz * dz <= r2 && dy <= 2.0
                            })
                            .map(|p| p.entity_id)
                            .collect()
                    };
                    for pid in inside {
                        cloud.consume_on_use();
                        let applied = self.apply_potion_to_player(pid, cloud.potion_id, 0.25);
                        for (eff_id, amp, dur) in applied.effects {
                            out.applied_effects.push((pid, eff_id, amp, dur));
                        }
                        if let Some(v) = applied.vitals_changed {
                            out.healed_players.push((pid, v));
                        }
                    }
                }
                if cloud.is_expired() {
                    cguard.remove(&cid);
                    out.despawned_items.push(cid);
                } else {
                    if tick_number.is_multiple_of(5) {
                        out.cloud_updates.push((
                            cid,
                            cloud.radius,
                            cloud.ticks_alive < cloud.wait_ticks,
                            cloud.argb_color,
                        ));
                    }
                    cguard.insert(cid, cloud);
                }
            }
        }

        // Auto-pickup nearby floating item drops within 2.0 blocks!
        {
            let mut pguard = self.players.write().expect("players lock");
            let mut dguard = self.item_drops.write().expect("item_drops lock");
            let drop_ids: Vec<i32> = dguard.keys().copied().collect();
            for drop_id in drop_ids {
                let Some(drop) = dguard.get(&drop_id).cloned() else {
                    continue;
                };
                if tick_number > drop.spawn_tick + 6_000 {
                    dguard.remove(&drop_id);
                    out.despawned_items.push(drop_id);
                    continue;
                }
                if tick_number < drop.spawn_tick + 4 {
                    continue;
                }
                let collector_id = pguard
                    .values()
                    .filter(|p| !p.vitals.is_dead() && p.game_mode != GameMode::Spectator)
                    .find(|p| {
                        let dx = p.position[0] - drop.position[0];
                        let dy = (p.position[1] + 0.5) - drop.position[1];
                        let dz = p.position[2] - drop.position[2];
                        dx * dx + dy * dy + dz * dz <= 2.15 * 2.15
                    })
                    .map(|p| p.entity_id);

                if let Some(pid) = collector_id
                    && let Some(collector) = pguard.get_mut(&pid)
                {
                    let stack = ItemStack::new(drop.item_id, drop.count);
                    let leftover = collector.inventory.insert(stack);
                    let picked = drop.count.saturating_sub(leftover.count);
                    if picked > 0 {
                        if leftover.is_empty() {
                            dguard.remove(&drop_id);
                        } else if let Some(d) = dguard.get_mut(&drop_id) {
                            d.count = leftover.count;
                        }
                        out.picked_up_items.push((
                            drop_id,
                            pid,
                            picked,
                            collector.inventory.clone(),
                        ));
                    }
                }
            }
        }

        // Tick floating XP Orbs: magnetic attraction, Mending repair & XP bar grant
        {
            let mut pguard = self.players.write().expect("players lock");
            let mut oguard = self.xp_orbs.write().expect("xp_orbs lock");
            let orb_ids: Vec<i32> = oguard.keys().copied().collect();
            for orb_id in orb_ids {
                let Some(mut orb) = oguard.get(&orb_id).cloned() else {
                    continue;
                };
                if orb.is_expired(tick_number) {
                    oguard.remove(&orb_id);
                    out.despawned_items.push(orb_id);
                    continue;
                }
                let nearest = pguard
                    .values()
                    .filter(|p| !p.vitals.is_dead() && p.game_mode != GameMode::Spectator)
                    .map(|p| {
                        let dx = p.position[0] - orb.position[0];
                        let dy = (p.position[1] + 0.6) - orb.position[1];
                        let dz = p.position[2] - orb.position[2];
                        (p.entity_id, p.position, dx * dx + dy * dy + dz * dz)
                    })
                    .min_by(|a, b| a.2.total_cmp(&b.2));

                if let Some((pid, ppos, d2)) = nearest {
                    if d2 <= WorldXpOrb::PICKUP_RADIUS * WorldXpOrb::PICKUP_RADIUS {
                        oguard.remove(&orb_id);
                        if let Some(collector) = pguard.get_mut(&pid) {
                            let (rem_xp, repaired_slots) =
                                collector.inventory.apply_mending_xp(orb.xp_value);
                            for (slot, st) in repaired_slots {
                                out.slot_updates.push((pid, slot, st));
                            }
                            if rem_xp > 0 {
                                let leveled = collector.vitals.add_experience(rem_xp);
                                out.xp_updates.push((pid, collector.vitals));
                                if leveled {
                                    out.levelup_players.push(pid);
                                }
                            }
                            out.collected_xp_orbs.push((orb_id, pid));
                        }
                        continue;
                    }
                    if orb.step_toward_player(ppos) {
                        out.moved_xp_orbs.push(orb.clone());
                        oguard.insert(orb_id, orb);
                    }
                }
            }
        }

        // Step active Boats & Minecarts (water buoyancy, rail tracking, detector/activator rails)
        {
            let mut vguard = self.vehicles.write().expect("vehicles lock");
            let v_ids: Vec<i32> = vguard.keys().copied().collect();
            let mut detector_edits: Vec<((i32, i32, i32), bool)> = Vec::new();
            for vid in v_ids {
                let Some(mut veh) = vguard.get(&vid).cloned() else {
                    continue;
                };
                let step_out = veh.step_physics(
                    |x, y, z| self.get_block(x, y, z) == generated_blocks::default_state::WATER,
                    |x, y, z| {
                        let st = self.get_block(x, y, z);
                        !sky_world::generated_blocks::is_air_state(st)
                            && st != generated_blocks::default_state::WATER
                    },
                    |x, y, z| {
                        let st = self.get_block(x, y, z);
                        let bare = sky_world::placement::bare_block_name(st);
                        if !sky_world::placement::is_rail_name(bare) {
                            return None;
                        }
                        let shape =
                            generated_blocks::state_property(st, "shape").unwrap_or("north_south");
                        let own_pow =
                            generated_blocks::state_property(st, "powered") == Some("true");
                        let adj_pow = own_pow
                            || [
                                (x + 1, y, z),
                                (x - 1, y, z),
                                (x, y, z + 1),
                                (x, y, z - 1),
                                (x, y - 1, z),
                            ]
                            .into_iter()
                            .any(|(ax, ay, az)| {
                                let ab = sky_world::placement::bare_block_name(
                                    self.get_block(ax, ay, az),
                                );
                                matches!(
                                    ab,
                                    "redstone_torch" | "redstone_wall_torch" | "redstone_block"
                                ) || generated_blocks::state_property(
                                    self.get_block(ax, ay, az),
                                    "powered",
                                ) == Some("true")
                            });
                        Some((bare, shape, adj_pow))
                    },
                );
                detector_edits.extend(step_out.detector_changes);
                if step_out.eject_riders {
                    let mut pguard = self.players.write().expect("players lock");
                    for p in pguard.values_mut() {
                        if p.riding_entity_id == Some(vid) {
                            p.riding_entity_id = None;
                            out.ejected_players.push((p.entity_id, vid));
                        }
                    }
                }
                if step_out.moved {
                    out.moved_vehicles.push(veh.clone());
                }
                vguard.insert(vid, veh);
            }
            drop(vguard);
            for (dpos, active) in detector_edits {
                let st = self.get_block(dpos.0, dpos.1, dpos.2);
                if sky_world::placement::bare_block_name(st) == "detector_rail"
                    && let Some(next_st) = generated_blocks::with_state_property(
                        st,
                        "powered",
                        if active { "true" } else { "false" },
                    )
                    && self.set_block(dpos.0, dpos.1, dpos.2, next_st)
                {
                    out.detector_updates.push((dpos, next_st));
                }
            }
        }

        // Step active Fishing Bobbers (`bite_countdown`, `DATA_BITING`)
        {
            let mut fguard = self.fishing_hooks.write().expect("fishing_hooks lock");
            let f_ids: Vec<i32> = fguard.keys().copied().collect();
            for fid in f_ids {
                let Some(mut hook) = fguard.get(&fid).cloned() else {
                    continue;
                };
                let prev_pos = hook.position;
                let meta_changed = hook.step_tick(|x, y, z| {
                    self.get_block(x, y, z) == generated_blocks::default_state::WATER
                });
                if meta_changed {
                    out.hook_meta_updates.push((
                        hook.entity_id,
                        hook.hooked_entity_id,
                        hook.is_biting(),
                    ));
                }
                let d2 = (hook.position[0] - prev_pos[0]).powi(2)
                    + (hook.position[1] - prev_pos[1]).powi(2)
                    + (hook.position[2] - prev_pos[2]).powi(2);
                if d2 > 1e-6 {
                    out.hook_moved.push(hook.clone());
                }
                fguard.insert(fid, hook);
            }
        }

        out
    }

    pub fn update_player_gamemode(&self, entity_id: i32, mode: GameMode) {
        if let Some(p) = self
            .players
            .write()
            .expect("players lock")
            .get_mut(&entity_id)
        {
            p.game_mode = mode;
        }
    }

    pub fn remove_player(&self, entity_id: i32) {
        let _ = self.dismount_player(entity_id);
        self.fishing_hooks
            .write()
            .expect("fishing_hooks lock")
            .retain(|_, h| h.owner_entity_id != entity_id);
        for mob in self.mobs.write().expect("mobs lock").values_mut() {
            if mob.leash_holder_eid == Some(entity_id) {
                mob.leash_holder_eid = None;
            }
        }
        self.players
            .write()
            .expect("players lock")
            .remove(&entity_id);
    }

    pub fn online_usernames(&self) -> Vec<String> {
        let mut names: Vec<String> = self
            .players
            .read()
            .expect("players lock")
            .values()
            .map(|p| p.username.clone())
            .collect();
        names.sort();
        names
    }

    pub async fn save_dirty_chunks(&self, force_all: bool) -> Result<usize> {
        let to_save: Vec<WorldChunk> = {
            let mut dirty = self.dirty_chunks.write().expect("dirty lock");
            let chunks = self.chunks.read().expect("chunks lock");
            if force_all {
                dirty.clear();
                chunks.values().cloned().collect()
            } else {
                let coords: Vec<ChunkPos> = dirty.drain().collect();
                coords
                    .into_iter()
                    .filter_map(|p| chunks.get(&p).cloned())
                    .collect()
            }
        };

        if to_save.is_empty() {
            return Ok(0);
        }

        let region_dir = self.region_dir.clone();
        tokio::task::spawn_blocking(move || -> Result<usize> {
            let now_secs = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap_or_default()
                .as_secs() as u32;

            let mut by_region: HashMap<(i32, i32), Vec<WorldChunk>> = HashMap::new();
            for c in to_save {
                by_region.entry(region_coords(c.pos)).or_default().push(c);
            }

            let mut total = 0usize;
            for ((rx, rz), list) in by_region {
                let path = region_file_path(&region_dir, rx, rz);
                let mut reg = AnvilRegion::load_or_create(&path)?;
                for c in &list {
                    reg.put_chunk(c, now_secs)?;
                    total += 1;
                }
                reg.save_atomic(&path)?;
            }
            Ok(total)
        })
        .await
        .context("join Anvil save worker")?
    }

    /// Auto-fills an open `2x2` or `3x3` crafting grid from the player's inventory for `c2s::PLACE_RECIPE`.
    pub fn apply_place_recipe(
        &self,
        entity_id: i32,
        container_id: i32,
        recipe_id: u32,
        use_max: bool,
    ) -> Option<(OpenedContainerSnapshot, PlayerInventory)> {
        let dp = sky_inventory::datapack::active_datapack()?;
        let recipe = dp.recipe_by_id(recipe_id)?;
        let mut pguard = self.players.write().expect("players lock");
        let p = pguard.get_mut(&entity_id)?;
        if p.container.container_id != container_id {
            return None;
        }
        let grid_side = match p.container.menu {
            MenuKind::Player => 2usize,
            MenuKind::Crafting => 3usize,
            _ => return None,
        };

        // Return any existing items in the crafting grid back to the player's inventory first.
        for g in &mut p.container.craft_grid {
            if !g.is_empty() {
                let rem = p.inventory.insert(*g);
                *g = rem;
            }
        }
        if p.container.craft_grid.iter().any(|s| !s.is_empty()) {
            return None;
        }

        let mut target_slots: Vec<Vec<u32>> = vec![Vec::new(); grid_side * grid_side];
        match &recipe.kind {
            sky_inventory::RuntimeRecipeKind::CraftingShaped {
                width,
                height,
                slots,
            } => {
                if (*width as usize) > grid_side || (*height as usize) > grid_side {
                    return None;
                }
                for y in 0..(*height as usize) {
                    for x in 0..(*width as usize) {
                        target_slots[y * grid_side + x] = slots[y * (*width as usize) + x].clone();
                    }
                }
            }
            sky_inventory::RuntimeRecipeKind::CraftingShapeless { ingredients } => {
                if ingredients.len() > grid_side * grid_side {
                    return None;
                }
                for (i, ing) in ingredients.iter().enumerate() {
                    target_slots[i] = ing.clone();
                }
            }
            _ => return None,
        }

        let rounds = if use_max { 64 } else { 1 };
        let mut filled_any = false;
        for _ in 0..rounds {
            // Check if we can fill one complete set of ingredients.
            let mut picks: Vec<Option<(usize, u32)>> = Vec::with_capacity(target_slots.len());
            let mut temp_counts = [0u8; 36];
            for (i, st) in p.inventory.main.iter().enumerate() {
                temp_counts[i] = st.count;
            }
            let mut ok = true;
            for req in &target_slots {
                if req.is_empty() {
                    picks.push(None);
                    continue;
                }
                if let Some((slot_idx, st)) =
                    p.inventory.main.iter().enumerate().find(|(idx, s)| {
                        !s.is_empty() && temp_counts[*idx] > 0 && req.contains(&s.item_id)
                    })
                {
                    temp_counts[slot_idx] -= 1;
                    picks.push(Some((slot_idx, st.item_id)));
                } else {
                    ok = false;
                    break;
                }
            }
            if !ok {
                break;
            }
            for (grid_idx, pick) in picks.into_iter().enumerate() {
                if let Some((inv_slot, item_id)) = pick {
                    p.inventory.main[inv_slot].count -= 1;
                    if p.inventory.main[inv_slot].count == 0 {
                        p.inventory.main[inv_slot] = ItemStack::EMPTY;
                    }
                    if p.container.craft_grid[grid_idx].is_empty() {
                        p.container.craft_grid[grid_idx] = ItemStack::new(item_id, 1);
                    } else if p.container.craft_grid[grid_idx].item_id == item_id
                        && p.container.craft_grid[grid_idx].count < 64
                    {
                        p.container.craft_grid[grid_idx].count += 1;
                    }
                    filled_any = true;
                }
            }
        }
        if !filled_any {
            return None;
        }

        p.container.state_id += 1;
        let view = sky_inventory::WindowSlotView {
            menu: p.container.menu,
            player_inv: &mut p.inventory,
            container_slots: &mut [],
            craft_grid: &mut p.container.craft_grid,
            carried: &mut p.container.carried,
            drag_slots: &mut p.container.drag_slots,
            drag_button: &mut p.container.drag_button,
        };
        let total = view.menu.total_slots();
        let slots: Vec<ItemStack> = (0..total).map(|i| view.get_slot(i)).collect();
        let snap = OpenedContainerSnapshot {
            container_id: p.container.container_id,
            state_id: p.container.state_id,
            menu: p.container.menu,
            slots,
            furnace_data: None,
            extra_data: Vec::new(),
        };
        Some((snap, p.inventory.clone()))
    }

    /// Applies all instant + timed effects of `potion_id` (`0..=45`) scaled by `duration_scale` to `entity_id`.
    pub fn apply_potion_to_player(
        &self,
        entity_id: i32,
        potion_id: u8,
        duration_scale: f32,
    ) -> AppliedPotionOutcome {
        let mut out = AppliedPotionOutcome::default();
        let mut pguard = self.players.write().expect("players lock");
        let Some(p) = pguard.get_mut(&entity_id) else {
            return out;
        };
        let specs = potion_effects(potion_id);
        let mut vitals_dirty = false;
        for &spec in specs {
            if is_instantaneous(spec.effect_id) {
                match spec.effect_id {
                    effect_id::INSTANT_HEALTH => {
                        let hp = 4.0 * (1 << spec.amplifier.min(3)) as f32 * duration_scale;
                        if p.vitals.heal_amount(hp) {
                            vitals_dirty = true;
                        }
                    }
                    effect_id::INSTANT_DAMAGE => {
                        let dmg = 6.0 * (1 << spec.amplifier.min(3)) as f32 * duration_scale;
                        if p.vitals.apply_damage_with_armor(dmg, 0) > 0.0 {
                            vitals_dirty = true;
                        }
                    }
                    effect_id::SATURATION => {
                        let food = (spec.amplifier as i32 + 1).max(1);
                        p.vitals.food = (p.vitals.food + food).min(20);
                        p.vitals.saturation =
                            (p.vitals.saturation + (food as f32) * 2.0).min(p.vitals.food as f32);
                        vitals_dirty = true;
                    }
                    _ => {}
                }
            } else {
                let dur = ((spec.duration_ticks as f32) * duration_scale)
                    .round()
                    .max(1.0) as i32;
                p.effects.apply(spec.effect_id, spec.amplifier, dur);
                if spec.effect_id == effect_id::ABSORPTION {
                    p.vitals.absorption =
                        p.vitals.absorption.max(4.0 * f32::from(spec.amplifier + 1));
                } else if spec.effect_id == effect_id::HEALTH_BOOST {
                    p.vitals.max_health = 20.0 + p.effects.health_boost_bonus();
                }
                out.effects.push((spec.effect_id, spec.amplifier, dur));
            }
        }
        if vitals_dirty {
            out.vitals_changed = Some(p.vitals);
        }
        out
    }
}

#[derive(Debug, Clone, Default)]
pub struct AppliedPotionOutcome {
    pub effects: Vec<(u32, u8, i32)>,
    pub vitals_changed: Option<PlayerVitals>,
}
