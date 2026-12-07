//! Clean-room Vanilla MC `26.3` cellular fluid simulation (`water` / `lava` levels `0..=15`),
//! scheduled tick queue, shortest-path slope lookahead, infinite water sources,
//! lava+water cobblestone/stone/obsidian generation, washable fragile blocks, and fire spread.

use crate::generated_blocks::{
    self, default_state, is_air_state, state_property, with_state_property,
};
use crate::placement::{Coord3, HorizDir, bare_block_name};
use std::collections::{BTreeMap, HashSet};

pub const WATER_TICK_DELAY: u64 = 5;
pub const LAVA_TICK_DELAY_OVERWORLD: u64 = 30;
pub const LAVA_TICK_DELAY_NETHER: u64 = 10;
pub const FIRE_TICK_DELAY: u64 = 30;

const LAVA_DEFAULT_STATE: u32 = 105;
const OBSIDIAN_DEFAULT_STATE: u32 = 4925;
const FIRE_DEFAULT_STATE: u32 = 4962;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FluidKind {
    Water,
    Lava,
}

impl FluidKind {
    #[inline]
    pub const fn tick_delay(self, is_nether: bool) -> u64 {
        match self {
            Self::Water => WATER_TICK_DELAY,
            Self::Lava => {
                if is_nether {
                    LAVA_TICK_DELAY_NETHER
                } else {
                    LAVA_TICK_DELAY_OVERWORLD
                }
            }
        }
    }

    #[inline]
    pub const fn drop_off(self, is_nether: bool) -> u8 {
        match self {
            Self::Water => 1,
            Self::Lava => {
                if is_nether {
                    1
                } else {
                    2
                }
            }
        }
    }
}

/// Returns `(FluidKind, level)` if `state_id` is `minecraft:water` or `minecraft:lava` (`0..=15`).
#[inline]
pub fn fluid_at(state_id: u32) -> Option<(FluidKind, u8)> {
    let bare = bare_block_name(state_id);
    let kind = match bare {
        "water" => FluidKind::Water,
        "lava" => FluidKind::Lava,
        _ => return None,
    };
    let lvl = state_property(state_id, "level")
        .and_then(|s| s.parse::<u8>().ok())
        .unwrap_or(0)
        .min(15);
    Some((kind, lvl))
}

/// Returns `true` if `state_id` carries `waterlogged=true`.
#[inline]
pub fn is_waterlogged(state_id: u32) -> bool {
    state_property(state_id, "waterlogged") == Some("true")
}

/// Returns `true` if `state_id` is pure water (`0..=15`) or `waterlogged=true`.
#[inline]
pub fn is_water_or_waterlogged(state_id: u32) -> bool {
    matches!(fluid_at(state_id), Some((FluidKind::Water, _))) || is_waterlogged(state_id)
}

/// Returns `true` if `state_id` is a water source (`water[level=0]` or `waterlogged=true`).
#[inline]
pub fn is_water_source(state_id: u32) -> bool {
    matches!(fluid_at(state_id), Some((FluidKind::Water, 0))) || is_waterlogged(state_id)
}

/// Returns `true` if `state_id` is a lava block (`lava[level=0..=15]`).
#[inline]
pub fn is_lava(state_id: u32) -> bool {
    matches!(fluid_at(state_id), Some((FluidKind::Lava, _)))
}

/// Returns `true` if `state_id` is `minecraft:fire` or `minecraft:soul_fire`.
#[inline]
pub fn is_fire(state_id: u32) -> bool {
    matches!(bare_block_name(state_id), "fire" | "soul_fire")
}

/// Resolves the MC `26.3` block state ID for `kind` at `level` (`0..=15`).
#[inline]
pub fn fluid_state_id(kind: FluidKind, level: u8) -> u32 {
    let base = match kind {
        FluidKind::Water => default_state::WATER,
        FluidKind::Lava => LAVA_DEFAULT_STATE,
    };
    let l = [
        "0", "1", "2", "3", "4", "5", "6", "7", "8", "9", "10", "11", "12", "13", "14", "15",
    ][usize::from(level.min(15))];
    with_state_property(base, "level", l).unwrap_or(base)
}

/// Returns `true` if `state_id` is non-solid fragile foliage/torch/rail that flowing fluid washes away.
#[inline]
pub fn is_washable_block(state_id: u32) -> bool {
    if is_air_state(state_id) {
        return false;
    }
    let bare = bare_block_name(state_id);
    matches!(
        bare,
        "torch"
            | "wall_torch"
            | "soul_torch"
            | "soul_wall_torch"
            | "redstone_torch"
            | "redstone_wall_torch"
            | "short_grass"
            | "tall_grass"
            | "fern"
            | "large_fern"
            | "dead_bush"
            | "dandelion"
            | "poppy"
            | "blue_orchid"
            | "allium"
            | "azure_bluet"
            | "red_tulip"
            | "orange_tulip"
            | "white_tulip"
            | "pink_tulip"
            | "oxeye_daisy"
            | "cornflower"
            | "lily_of_the_valley"
            | "sugar_cane"
            | "wheat"
            | "carrots"
            | "potatoes"
            | "beetroots"
            | "snow"
            | "vine"
            | "glow_lichen"
            | "fire"
            | "soul_fire"
            | "rail"
            | "powered_rail"
            | "detector_rail"
            | "activator_rail"
            | "redstone_wire"
            | "lever"
            | "cobweb"
    )
}

/// Returns `true` if `state_id` is flammable (can catch fire from lava or adjacent fire).
#[inline]
pub fn is_flammable_block(state_id: u32) -> bool {
    let bare = bare_block_name(state_id);
    bare.ends_with("_planks")
        || bare.ends_with("_log")
        || bare.ends_with("_wood")
        || bare.ends_with("_leaves")
        || bare.ends_with("_wool")
        || bare.ends_with("_fence")
        || bare.ends_with("_fence_gate")
        || bare.ends_with("_stairs") && !bare.contains("stone") && !bare.contains("brick")
        || matches!(
            bare,
            "crafting_table" | "bookshelf" | "hay_block" | "short_grass" | "tall_grass" | "fern"
        )
}

/// Returns `true` if fluid `kind` can flow into `target_state` (air, washable block, or weaker/different fluid).
#[inline]
fn can_fluid_enter(target_state: u32) -> bool {
    is_air_state(target_state)
        || is_washable_block(target_state)
        || fluid_at(target_state).is_some()
}

/// Returns `true` if `target_state` blocks fluid flow (not air, not washable, not fluid).
#[inline]
fn blocks_fluid_flow(target_state: u32) -> bool {
    !is_air_state(target_state)
        && !is_washable_block(target_state)
        && fluid_at(target_state).is_none()
}

/// Deduplicated scheduled tick queue for fluids and fire blocks.
#[derive(Debug, Default)]
pub struct FluidTickQueue {
    by_tick: BTreeMap<u64, Vec<Coord3>>,
    pending: HashSet<(u64, Coord3)>,
}

impl FluidTickQueue {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn is_empty(&self) -> bool {
        self.by_tick.is_empty()
    }

    pub fn pending_count(&self) -> usize {
        self.pending.len()
    }

    pub fn schedule(&mut self, target_tick: u64, pos: Coord3) {
        if pos.1 < crate::OVERWORLD_MIN_Y || pos.1 >= crate::OVERWORLD_MIN_Y + 384 {
            return;
        }
        if self.pending.insert((target_tick, pos)) {
            self.by_tick.entry(target_tick).or_default().push(pos);
        }
    }

    pub fn schedule_pos_and_neighbors(&mut self, target_tick: u64, pos: Coord3) {
        self.schedule(target_tick, pos);
        for (dx, dy, dz) in [
            (-1, 0, 0),
            (1, 0, 0),
            (0, -1, 0),
            (0, 1, 0),
            (0, 0, -1),
            (0, 0, 1),
        ] {
            self.schedule(target_tick, (pos.0 + dx, pos.1 + dy, pos.2 + dz));
        }
    }

    /// Pops up to `limit` coordinates due at or before `current_tick`.
    pub fn pop_due(&mut self, current_tick: u64, limit: usize) -> Vec<Coord3> {
        let mut due = Vec::new();
        while due.len() < limit {
            let Some(&first_tick) = self.by_tick.keys().next() else {
                break;
            };
            if first_tick > current_tick {
                break;
            }
            let Some(mut coords) = self.by_tick.remove(&first_tick) else {
                break;
            };
            let take = limit - due.len();
            if coords.len() <= take {
                for p in coords {
                    self.pending.remove(&(first_tick, p));
                    due.push(p);
                }
            } else {
                let rest = coords.split_off(take);
                for p in coords {
                    self.pending.remove(&(first_tick, p));
                    due.push(p);
                }
                self.by_tick.insert(first_tick, rest);
            }
        }
        due
    }
}

#[derive(Debug, Default)]
pub struct FluidStepOutcome {
    pub edits: Vec<(Coord3, u32)>,
    pub dropped_blocks: Vec<(Coord3, u32)>,
    pub schedule_ticks: Vec<(Coord3, u64)>,
}

/// Shortest-path horizontal slope lookahead (up to 4 blocks) matching Vanilla `FlowingFluid.getSlopeDistance`.
fn slope_distance(
    start: Coord3,
    dir: HorizDir,
    kind: FluidKind,
    depth: u8,
    get_block: &dyn Fn(i32, i32, i32) -> u32,
) -> u8 {
    if depth > 4 {
        return 5;
    }
    let below = get_block(start.0, start.1 - 1, start.2);
    if !blocks_fluid_flow(below) && fluid_at(below).is_none_or(|(k, l)| k == kind && l > 0) {
        return depth;
    }
    if depth == 4 {
        return 5;
    }
    let mut best = 5u8;
    for next_dir in HorizDir::ALL {
        if next_dir == dir.opposite() {
            continue;
        }
        let (dx, _, dz) = next_dir.offset();
        let np = (start.0 + dx, start.1, start.2 + dz);
        let nst = get_block(np.0, np.1, np.2);
        if blocks_fluid_flow(nst) {
            continue;
        }
        if matches!(fluid_at(nst), Some((k, 0)) if k == kind) {
            continue;
        }
        let sub = slope_distance(np, next_dir, kind, depth + 1, get_block);
        if sub < best {
            best = sub;
        }
    }
    best
}

/// Computes one cellular fluid or fire tick at `pos`.
pub fn step_fluid_or_fire_at(
    pos: Coord3,
    is_nether: bool,
    raining_at_pos: bool,
    rng_seed: u64,
    get_block: &dyn Fn(i32, i32, i32) -> u32,
) -> FluidStepOutcome {
    let mut out = FluidStepOutcome::default();
    let cur = get_block(pos.0, pos.1, pos.2);

    // Handle Fire extinguishment & limited spread
    if is_fire(cur) {
        let wet_neighbor = raining_at_pos
            || [
                (0, 1, 0),
                (0, -1, 0),
                (-1, 0, 0),
                (1, 0, 0),
                (0, 0, -1),
                (0, 0, 1),
            ]
            .into_iter()
            .any(|(dx, dy, dz)| {
                is_water_or_waterlogged(get_block(pos.0 + dx, pos.1 + dy, pos.2 + dz))
            });
        if wet_neighbor {
            out.edits.push((pos, default_state::AIR));
            return out;
        }
        let below = get_block(pos.0, pos.1 - 1, pos.2);
        let flammable_nearby = [
            (0, -1, 0),
            (-1, 0, 0),
            (1, 0, 0),
            (0, 0, -1),
            (0, 0, 1),
            (0, 1, 0),
        ]
        .into_iter()
        .any(|(dx, dy, dz)| is_flammable_block(get_block(pos.0 + dx, pos.1 + dy, pos.2 + dz)));
        let eternal_base = matches!(
            bare_block_name(below),
            "netherrack" | "magma_block" | "soul_sand" | "soul_soil"
        );
        if !eternal_base && !flammable_nearby && (rng_seed & 0x3) == 0 {
            out.edits.push((pos, default_state::AIR));
            return out;
        }
        // Small chance to spread to one adjacent air cell touching a flammable block
        if (rng_seed & 0x7) == 0 {
            let dir_idx = ((rng_seed >> 3) & 0x3) as usize;
            let d = HorizDir::ALL[dir_idx].offset();
            let cand = (pos.0 + d.0, pos.1, pos.2 + d.2);
            if is_air_state(get_block(cand.0, cand.1, cand.2)) {
                let touches_flammable = [(0, -1, 0), (-1, 0, 0), (1, 0, 0), (0, 0, -1), (0, 0, 1)]
                    .into_iter()
                    .any(|(dx, dy, dz)| {
                        is_flammable_block(get_block(cand.0 + dx, cand.1 + dy, cand.2 + dz))
                    });
                if touches_flammable {
                    out.edits.push((cand, FIRE_DEFAULT_STATE));
                    out.schedule_ticks.push((cand, FIRE_TICK_DELAY));
                }
            }
        }
        out.schedule_ticks.push((pos, FIRE_TICK_DELAY));
        return out;
    }

    // Waterlogged blocks act as persistent water sources that spread outward
    let (kind, mut level, is_wl) = if let Some((k, l)) = fluid_at(cur) {
        (k, l, false)
    } else if is_waterlogged(cur) {
        (FluidKind::Water, 0, true)
    } else {
        return out;
    };

    let delay = kind.tick_delay(is_nether);
    let drop_off = kind.drop_off(is_nether);

    // 1. Lava + Water mixing check when ticking a Lava block
    if kind == FluidKind::Lava {
        let touches_water = [(0, 1, 0), (-1, 0, 0), (1, 0, 0), (0, 0, -1), (0, 0, 1)]
            .into_iter()
            .any(|(dx, dy, dz)| {
                is_water_or_waterlogged(get_block(pos.0 + dx, pos.1 + dy, pos.2 + dz))
            });
        if touches_water {
            let solid = if level == 0 {
                OBSIDIAN_DEFAULT_STATE
            } else {
                default_state::COBBLESTONE
            };
            out.edits.push((pos, solid));
            return out;
        }
        // Lava occasionally ignites adjacent flammable blocks
        if (rng_seed & 0x3) == 0 {
            let dir_idx = ((rng_seed >> 2) & 0x3) as usize;
            let d = HorizDir::ALL[dir_idx].offset();
            let cand = (pos.0 + d.0, pos.1 + 1, pos.2 + d.2);
            if is_air_state(get_block(cand.0, cand.1, cand.2))
                && is_flammable_block(get_block(cand.0 + d.0, cand.1, cand.2 + d.2))
            {
                out.edits.push((cand, FIRE_DEFAULT_STATE));
                out.schedule_ticks.push((cand, FIRE_TICK_DELAY));
            }
        }
    }

    // 2. Non-source fluid decay / infinite water source calculation
    if !is_wl && level > 0 {
        let above = get_block(pos.0, pos.1 + 1, pos.2);
        let above_same = match kind {
            FluidKind::Water => is_water_or_waterlogged(above),
            FluidKind::Lava => is_lava(above),
        };

        let new_level = if above_same {
            8u8
        } else {
            let mut min_nb = u8::MAX;
            let mut source_count = 0u8;
            for dir in HorizDir::ALL {
                let (dx, _, dz) = dir.offset();
                let nb = get_block(pos.0 + dx, pos.1, pos.2 + dz);
                let nb_lvl = if kind == FluidKind::Water && is_waterlogged(nb) {
                    Some(0u8)
                } else if let Some((nk, nl)) = fluid_at(nb)
                    && nk == kind
                {
                    Some(nl)
                } else {
                    None
                };
                if let Some(nl) = nb_lvl {
                    if nl == 0 {
                        source_count += 1;
                    }
                    let eff = if nl >= 8 { 0 } else { nl };
                    min_nb = min_nb.min(eff);
                }
            }

            let below = get_block(pos.0, pos.1 - 1, pos.2);
            let below_supports_source =
                blocks_fluid_flow(below) || (kind == FluidKind::Water && is_water_source(below));
            if kind == FluidKind::Water && source_count >= 2 && below_supports_source {
                0
            } else {
                min_nb.saturating_add(drop_off)
            }
        };

        if new_level > 7 && new_level != 8 {
            out.edits.push((pos, default_state::AIR));
            return out;
        }
        if new_level != level {
            level = new_level;
            out.edits.push((pos, fluid_state_id(kind, level)));
            out.schedule_ticks.push((pos, delay));
            if level > 7 && level != 8 {
                return out;
            }
        }
    }

    // 3. Downward flow check
    let below_pos = (pos.0, pos.1 - 1, pos.2);
    let below_state = get_block(below_pos.0, below_pos.1, below_pos.2);

    // Opposite fluid vertical reactions
    if kind == FluidKind::Water && is_lava(below_state) {
        let lava_lvl = fluid_at(below_state).map(|(_, l)| l).unwrap_or(1);
        let result_block = if lava_lvl == 0 {
            OBSIDIAN_DEFAULT_STATE
        } else {
            default_state::STONE
        };
        out.edits.push((below_pos, result_block));
        return out;
    }
    if kind == FluidKind::Lava
        && is_water_or_waterlogged(below_state)
        && !is_waterlogged(below_state)
    {
        out.edits.push((below_pos, default_state::STONE));
        return out;
    }

    let below_same_source = match kind {
        FluidKind::Water => is_water_source(below_state),
        FluidKind::Lava => matches!(fluid_at(below_state), Some((FluidKind::Lava, 0))),
    };
    let below_same_fluid = fluid_at(below_state).is_some_and(|(k, _)| k == kind);

    let mut flowed_down_fresh = false;
    if can_fluid_enter(below_state) && !below_same_fluid {
        if is_washable_block(below_state) {
            out.dropped_blocks.push((below_pos, below_state));
        }
        out.edits.push((below_pos, fluid_state_id(kind, 8)));
        out.schedule_ticks.push((below_pos, delay));
        flowed_down_fresh = true;
    }

    // 4. Horizontal spread (when supported from below or falling onto same source, or if source!)
    let effective_level = if level >= 8 { 0 } else { level };
    let can_spread_horiz = effective_level + drop_off <= 7
        && (!flowed_down_fresh || level == 0)
        && (blocks_fluid_flow(below_state)
            || below_same_source
            || (level == 0 && !flowed_down_fresh));

    if can_spread_horiz {
        let next_lvl = effective_level + drop_off;
        let mut dir_scores: Vec<(HorizDir, Coord3, u32, u8)> = Vec::with_capacity(4);
        let mut min_slope = u8::MAX;

        for dir in HorizDir::ALL {
            let (dx, _, dz) = dir.offset();
            let np = (pos.0 + dx, pos.1, pos.2 + dz);
            let nst = get_block(np.0, np.1, np.2);

            // Handle opposite fluid horizontal contact
            if kind == FluidKind::Lava && is_water_or_waterlogged(nst) {
                continue;
            }
            if kind == FluidKind::Water && is_lava(nst) {
                let ll = fluid_at(nst).map(|(_, l)| l).unwrap_or(1);
                let solid = if ll == 0 {
                    OBSIDIAN_DEFAULT_STATE
                } else {
                    default_state::COBBLESTONE
                };
                out.edits.push((np, solid));
                continue;
            }

            if !can_fluid_enter(nst) {
                continue;
            }
            if let Some((nk, nl)) = fluid_at(nst)
                && nk == kind
                && (nl == 0 || nl <= next_lvl)
            {
                continue;
            }
            let score = slope_distance(np, dir, kind, 1, get_block);
            min_slope = min_slope.min(score);
            dir_scores.push((dir, np, nst, score));
        }

        for (_dir, np, nst, score) in dir_scores {
            if score == min_slope {
                if is_washable_block(nst) {
                    out.dropped_blocks.push((np, nst));
                }
                out.edits.push((np, fluid_state_id(kind, next_lvl)));
                out.schedule_ticks.push((np, delay));
            }
        }
    }

    out
}

/// Resolves right-clicking with `minecraft:bucket`, `minecraft:water_bucket`, or `minecraft:lava_bucket`.
/// Returns `(replacement_item_key, block_edits)` if the bucket action succeeded.
pub fn resolve_bucket_interaction(
    held_item_key: &str,
    clicked_pos: Coord3,
    adjacent_pos: Coord3,
    sneaking: bool,
    get_block: &dyn Fn(i32, i32, i32) -> u32,
) -> Option<(&'static str, Vec<(Coord3, u32)>)> {
    let clicked_st = get_block(clicked_pos.0, clicked_pos.1, clicked_pos.2);
    match held_item_key {
        "minecraft:bucket" => {
            if let Some((kind, lvl)) = fluid_at(clicked_st)
                && lvl == 0
            {
                let filled = match kind {
                    FluidKind::Water => "minecraft:water_bucket",
                    FluidKind::Lava => "minecraft:lava_bucket",
                };
                return Some((filled, vec![(clicked_pos, default_state::AIR)]));
            }
            if is_waterlogged(clicked_st)
                && let Some(unlogged) = with_state_property(clicked_st, "waterlogged", "false")
            {
                return Some(("minecraft:water_bucket", vec![(clicked_pos, unlogged)]));
            }
            let adj_st = get_block(adjacent_pos.0, adjacent_pos.1, adjacent_pos.2);
            if let Some((kind, lvl)) = fluid_at(adj_st)
                && lvl == 0
            {
                let filled = match kind {
                    FluidKind::Water => "minecraft:water_bucket",
                    FluidKind::Lava => "minecraft:lava_bucket",
                };
                return Some((filled, vec![(adjacent_pos, default_state::AIR)]));
            }
            None
        }
        "minecraft:water_bucket" => {
            if !sneaking
                && state_property(clicked_st, "waterlogged") == Some("false")
                && let Some(logged) = with_state_property(clicked_st, "waterlogged", "true")
            {
                return Some(("minecraft:bucket", vec![(clicked_pos, logged)]));
            }
            let target_pos = if is_air_state(clicked_st)
                || is_washable_block(clicked_st)
                || fluid_at(clicked_st).is_some()
            {
                clicked_pos
            } else {
                adjacent_pos
            };
            let dst_st = get_block(target_pos.0, target_pos.1, target_pos.2);
            if is_air_state(dst_st) || is_washable_block(dst_st) || fluid_at(dst_st).is_some() {
                if matches!(fluid_at(dst_st), Some((FluidKind::Water, 0))) {
                    return None;
                }
                if is_lava(dst_st) {
                    let ll = fluid_at(dst_st).map(|(_, l)| l).unwrap_or(1);
                    let res = if ll == 0 {
                        OBSIDIAN_DEFAULT_STATE
                    } else {
                        default_state::COBBLESTONE
                    };
                    return Some(("minecraft:bucket", vec![(target_pos, res)]));
                }
                return Some((
                    "minecraft:bucket",
                    vec![(target_pos, fluid_state_id(FluidKind::Water, 0))],
                ));
            }
            None
        }
        "minecraft:lava_bucket" => {
            let target_pos = if is_air_state(clicked_st)
                || is_washable_block(clicked_st)
                || fluid_at(clicked_st).is_some()
            {
                clicked_pos
            } else {
                adjacent_pos
            };
            let dst_st = get_block(target_pos.0, target_pos.1, target_pos.2);
            if is_air_state(dst_st) || is_washable_block(dst_st) || fluid_at(dst_st).is_some() {
                if matches!(fluid_at(dst_st), Some((FluidKind::Lava, 0))) {
                    return None;
                }
                return Some((
                    "minecraft:bucket",
                    vec![(target_pos, fluid_state_id(FluidKind::Lava, 0))],
                ));
            }
            None
        }
        _ => None,
    }
}

/// Raycasts from `eye` along `dir` up to `max_dist` hitting solid blocks OR fluid source blocks.
pub fn raycast_fluid_or_block(
    eye: [f64; 3],
    dir: [f64; 3],
    max_dist: f64,
    get_block: &dyn Fn(i32, i32, i32) -> u32,
) -> Option<(Coord3, Coord3)> {
    let len = (dir[0] * dir[0] + dir[1] * dir[1] + dir[2] * dir[2]).sqrt();
    if len < 1e-6 {
        return None;
    }
    let dx = dir[0] / len;
    let dy = dir[1] / len;
    let dz = dir[2] / len;
    let step = 0.05;
    let steps = (max_dist / step) as usize;
    let mut prev = (
        eye[0].floor() as i32,
        eye[1].floor() as i32,
        eye[2].floor() as i32,
    );
    for i in 1..=steps {
        let t = (i as f64) * step;
        let cur = (
            (eye[0] + dx * t).floor() as i32,
            (eye[1] + dy * t).floor() as i32,
            (eye[2] + dz * t).floor() as i32,
        );
        if cur != prev {
            let st = get_block(cur.0, cur.1, cur.2);
            let is_source = matches!(fluid_at(st), Some((_, 0))) || is_waterlogged(st);
            if !generated_blocks::is_air_state(st) && (fluid_at(st).is_none() || is_source) {
                return Some((cur, prev));
            }
            prev = cur;
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    #[test]
    fn default_fluid_and_fire_constants_match_generated_table() {
        assert_eq!(
            Some(LAVA_DEFAULT_STATE),
            generated_blocks::default_state_by_name("lava")
        );
        assert_eq!(
            Some(OBSIDIAN_DEFAULT_STATE),
            generated_blocks::default_state_by_name("obsidian")
        );
        assert_eq!(
            Some(FIRE_DEFAULT_STATE),
            generated_blocks::default_state_by_name("fire")
        );
    }

    #[test]
    fn water_flows_horizontally_creates_infinite_source_and_falls() {
        let mut blocks: HashMap<Coord3, u32> = HashMap::new();
        for x in -6..=6 {
            for z in -6..=6 {
                blocks.insert((x, 60, z), default_state::STONE);
            }
        }
        // Two water sources separated by 1 air block -> infinite source forms at (0, 61, 0)!
        blocks.insert((-1, 61, 0), fluid_state_id(FluidKind::Water, 0));
        blocks.insert((1, 61, 0), fluid_state_id(FluidKind::Water, 0));

        let out_l = step_fluid_or_fire_at((-1, 61, 0), false, false, 1, &|x, y, z| {
            *blocks.get(&(x, y, z)).unwrap_or(&default_state::AIR)
        });
        for (p, st) in out_l.edits {
            blocks.insert(p, st);
        }
        assert_eq!(
            fluid_at(*blocks.get(&(0, 61, 0)).unwrap_or(&default_state::AIR)),
            Some((FluidKind::Water, 1)),
            "first tick spreads level 1 into center"
        );

        let out_c = step_fluid_or_fire_at((0, 61, 0), false, false, 2, &|x, y, z| {
            *blocks.get(&(x, y, z)).unwrap_or(&default_state::AIR)
        });
        for (p, st) in out_c.edits {
            blocks.insert(p, st);
        }
        assert_eq!(
            fluid_at(*blocks.get(&(0, 61, 0)).unwrap_or(&default_state::AIR)),
            Some((FluidKind::Water, 0)),
            "two adjacent sources form an infinite water source"
        );

        // Water flowing off an edge falls downward with falling level 8
        blocks.remove(&(0, 60, 1));
        blocks.insert((0, 61, 1), fluid_state_id(FluidKind::Water, 1));
        let out_drop = step_fluid_or_fire_at((0, 61, 1), false, false, 4, &|x, y, z| {
            *blocks.get(&(x, y, z)).unwrap_or(&default_state::AIR)
        });
        assert!(
            out_drop
                .edits
                .iter()
                .any(|&(p, st)| p == (0, 60, 1) && fluid_at(st) == Some((FluidKind::Water, 8))),
            "water should fall downward as level 8"
        );
    }

    #[test]
    fn slope_lookahead_steers_toward_nearest_drop() {
        let mut blocks: HashMap<Coord3, u32> = HashMap::new();
        for x in -6..=6 {
            for z in -6..=6 {
                blocks.insert((x, 60, z), default_state::STONE);
            }
        }
        // Drop-off 2 blocks South of source at (0, 61, 0)
        blocks.remove(&(0, 60, 2));
        blocks.insert((0, 61, 0), fluid_state_id(FluidKind::Water, 0));

        let out = step_fluid_or_fire_at((0, 61, 0), false, false, 1, &|x, y, z| {
            *blocks.get(&(x, y, z)).unwrap_or(&default_state::AIR)
        });
        assert_eq!(
            out.edits,
            vec![((0, 61, 1), fluid_state_id(FluidKind::Water, 1))],
            "slope lookahead should steer water toward the drop at (0, 60, 2)"
        );
    }

    #[test]
    fn lava_plus_water_creates_obsidian_and_cobblestone() {
        let mut blocks: HashMap<Coord3, u32> = HashMap::new();
        blocks.insert((0, 64, 0), fluid_state_id(FluidKind::Lava, 0));
        blocks.insert((1, 64, 0), fluid_state_id(FluidKind::Water, 1));

        let obs = step_fluid_or_fire_at((0, 64, 0), false, false, 0, &|x, y, z| {
            *blocks.get(&(x, y, z)).unwrap_or(&default_state::AIR)
        });
        assert_eq!(obs.edits, vec![((0, 64, 0), OBSIDIAN_DEFAULT_STATE)]);

        blocks.insert((0, 64, 0), fluid_state_id(FluidKind::Lava, 2));
        let cobble = step_fluid_or_fire_at((0, 64, 0), false, false, 0, &|x, y, z| {
            *blocks.get(&(x, y, z)).unwrap_or(&default_state::AIR)
        });
        assert_eq!(cobble.edits, vec![((0, 64, 0), default_state::COBBLESTONE)]);
    }

    #[test]
    fn bucket_fills_waterlogs_and_empties() {
        let mut blocks: HashMap<Coord3, u32> = HashMap::new();
        blocks.insert((2, 64, 2), fluid_state_id(FluidKind::Water, 0));
        let stair = generated_blocks::default_state_by_name("oak_stairs").unwrap();
        blocks.insert((3, 64, 2), stair);
        let get = |x, y, z| *blocks.get(&(x, y, z)).unwrap_or(&default_state::AIR);

        let (filled, edits) =
            resolve_bucket_interaction("minecraft:bucket", (2, 64, 2), (2, 65, 2), false, &get)
                .unwrap();
        assert_eq!(filled, "minecraft:water_bucket");
        assert_eq!(edits, vec![((2, 64, 2), default_state::AIR)]);

        let (emptied, wl_edits) = resolve_bucket_interaction(
            "minecraft:water_bucket",
            (3, 64, 2),
            (3, 65, 2),
            false,
            &get,
        )
        .unwrap();
        assert_eq!(emptied, "minecraft:bucket");
        assert_eq!(state_property(wl_edits[0].1, "waterlogged"), Some("true"));
    }
}
