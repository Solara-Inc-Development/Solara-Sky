//! Clean-room Vanilla MC `26.3` Farming & Crop Growth engine:
//! - Hoe tilling (`dirt`/`grass_block`/`dirt_path` -> `farmland[moisture=0|7]`)
//! - Farmland water hydration (`±4` horizontal scan on `y` and `y+1`) & dry reversion
//! - Crop planting (`wheat_seeds`, `carrot`, `potato`, `beetroot_seeds`) on `farmland`
//! - Folia random-tick crop growth (`wheat`/`carrots`/`potatoes` `0..=7`, `beetroots` `0..=3`)
//! - Bone Meal acceleration (`+2..=5` for 8-stage crops, `+1` for beetroots)
//! - Crop harvest loot & Ore XP drop lookup (with Fortune & Silk Touch support)

use crate::fluids::is_water_or_waterlogged;
use crate::generated_blocks::{
    self, block_by_state_id, default_state, is_air_state, state_property, with_state_property,
};
use sky_data::generated_items::id as item_id;

/// Crop kind & maximum Vanilla growth age (`7` for wheat/carrots/potatoes, `3` for beetroots).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CropKind {
    Wheat,
    Carrots,
    Potatoes,
    Beetroots,
}

impl CropKind {
    pub const fn max_age(self) -> u8 {
        match self {
            Self::Wheat | Self::Carrots | Self::Potatoes => 7,
            Self::Beetroots => 3,
        }
    }

    pub const fn block_name(self) -> &'static str {
        match self {
            Self::Wheat => "minecraft:wheat",
            Self::Carrots => "minecraft:carrots",
            Self::Potatoes => "minecraft:potatoes",
            Self::Beetroots => "minecraft:beetroots",
        }
    }

    pub fn from_block_name(name: &str) -> Option<Self> {
        match name.strip_prefix("minecraft:").unwrap_or(name) {
            "wheat" => Some(Self::Wheat),
            "carrots" => Some(Self::Carrots),
            "potatoes" => Some(Self::Potatoes),
            "beetroots" => Some(Self::Beetroots),
            _ => None,
        }
    }

    pub const fn from_seed_item(item: u32) -> Option<Self> {
        match item {
            item_id::WHEAT_SEEDS => Some(Self::Wheat),
            item_id::CARROT => Some(Self::Carrots),
            item_id::POTATO => Some(Self::Potatoes),
            item_id::BEETROOT_SEEDS => Some(Self::Beetroots),
            _ => None,
        }
    }

    pub fn state_with_age(self, age: u8) -> Option<u32> {
        let base = generated_blocks::default_state_by_name(self.block_name())?;
        let clamped = age.min(self.max_age());
        let age_str = match clamped {
            0 => "0",
            1 => "1",
            2 => "2",
            3 => "3",
            4 => "4",
            5 => "5",
            6 => "6",
            _ => "7",
        };
        with_state_property(base, "age", age_str)
    }
}

/// Checks if `state_id` is a crop block and returns `(CropKind, current_age)`.
pub fn inspect_crop_state(state_id: u32) -> Option<(CropKind, u8)> {
    let b = block_by_state_id(state_id)?;
    let kind = CropKind::from_block_name(b.name)?;
    let age = state_property(state_id, "age")
        .and_then(|s| s.parse::<u8>().ok())
        .unwrap_or(0);
    Some((kind, age))
}

#[inline]
pub fn is_farmland_state(state_id: u32) -> bool {
    block_by_state_id(state_id).is_some_and(|b| b.name == "minecraft:farmland")
}

pub fn farmland_moisture(state_id: u32) -> Option<u8> {
    if !is_farmland_state(state_id) {
        return None;
    }
    state_property(state_id, "moisture").and_then(|s| s.parse::<u8>().ok())
}

pub fn farmland_with_moisture(moisture: u8) -> Option<u32> {
    let base = generated_blocks::default_state_by_name("minecraft:farmland")?;
    let m_str = match moisture.min(7) {
        0 => "0",
        1 => "1",
        2 => "2",
        3 => "3",
        4 => "4",
        5 => "5",
        6 => "6",
        _ => "7",
    };
    with_state_property(base, "moisture", m_str)
}

/// Checks whether a water block (or waterlogged block) exists within the Vanilla `9x2x9` hydration box
/// (`dx in -4..=4`, `dz in -4..=4`, `dy in 0..=1`) around farmland at `(x, y, z)`.
pub fn has_nearby_water(pos: (i32, i32, i32), get_block: impl Fn(i32, i32, i32) -> u32) -> bool {
    let (x, y, z) = pos;
    for dy in 0..=1 {
        for dz in -4..=4 {
            for dx in -4..=4 {
                if is_water_or_waterlogged(get_block(x + dx, y + dy, z + dz)) {
                    return true;
                }
            }
        }
    }
    false
}

/// Resolves right-clicking a block at `clicked_pos` with a Hoe (`dirt`/`grass_block`/`dirt_path` -> `farmland`).
pub fn try_till_with_hoe(
    clicked_pos: (i32, i32, i32),
    get_block: impl Fn(i32, i32, i32) -> u32,
) -> Option<u32> {
    let (x, y, z) = clicked_pos;
    let cur = get_block(x, y, z);
    let b = block_by_state_id(cur)?;
    let tillable = matches!(
        b.name,
        "minecraft:dirt" | "minecraft:grass_block" | "minecraft:dirt_path"
    );
    if !tillable {
        return None;
    }
    if !is_air_state(get_block(x, y + 1, z)) {
        return None;
    }
    let moisture = if has_nearby_water(clicked_pos, &get_block) {
        7
    } else {
        0
    };
    farmland_with_moisture(moisture)
}

/// Resolves planting a crop seed on top of `farmland` (`clicked_pos` = farmland, `face == 1` Up).
pub fn try_plant_crop(
    seed_item_id: u32,
    clicked_pos: (i32, i32, i32),
    face_direction: i32,
    get_block: impl Fn(i32, i32, i32) -> u32,
) -> Option<((i32, i32, i32), u32)> {
    if face_direction != 1 {
        return None;
    }
    let crop = CropKind::from_seed_item(seed_item_id)?;
    let (x, y, z) = clicked_pos;
    if !is_farmland_state(get_block(x, y, z)) {
        return None;
    }
    let plant_pos = (x, y + 1, z);
    if plant_pos.1 >= 320 || !is_air_state(get_block(plant_pos.0, plant_pos.1, plant_pos.2)) {
        return None;
    }
    let state = crop.state_with_age(0)?;
    Some((plant_pos, state))
}

/// Applies Bone Meal to a crop at `state_id`, returning the new grown `state_id` if immature.
pub fn apply_bone_meal_to_crop(state_id: u32, rng_seed: u64) -> Option<u32> {
    let (crop, age) = inspect_crop_state(state_id)?;
    let max_age = crop.max_age();
    if age >= max_age {
        return None;
    }
    let inc = match crop {
        CropKind::Beetroots => 1,
        _ => 2 + ((rng_seed % 4) as u8), // Vanilla +2..=5
    };
    crop.state_with_age((age + inc).min(max_age))
}

/// Computes a random-tick update for `farmland` moisture or `crop` growth at `(wx, wy, wz)`.
pub fn step_farming_random_tick(
    pos: (i32, i32, i32),
    cur_state: u32,
    rng_val: u64,
    get_block: impl Fn(i32, i32, i32) -> u32,
) -> Option<u32> {
    // 1. Farmland hydration / drying
    if let Some(m) = farmland_moisture(cur_state) {
        if has_nearby_water(pos, &get_block) {
            if m < 7 {
                return farmland_with_moisture(7);
            }
            return None;
        }
        if m > 0 {
            return farmland_with_moisture(m - 1);
        }
        // Dry farmland with no crop on top reverts to dirt
        let above = get_block(pos.0, pos.1 + 1, pos.2);
        if inspect_crop_state(above).is_none() {
            return Some(default_state::DIRT);
        }
        return None;
    }

    // 2. Crop growth
    if let Some((crop, age)) = inspect_crop_state(cur_state) {
        if age >= crop.max_age() {
            return None;
        }
        let below = get_block(pos.0, pos.1 - 1, pos.2);
        let hydrated = farmland_moisture(below).unwrap_or(0) > 0;
        // Hydrated farmland grows ~3x faster than dry farmland
        let chance_mod = if hydrated { 2 } else { 6 };
        if rng_val.is_multiple_of(chance_mod) {
            return crop.state_with_age(age + 1);
        }
    }

    None
}

/// Computes Survival drops for breaking a crop block (including `Fortune` bonus on mature crops).
pub fn crop_harvest_drops(
    state_id: u32,
    fortune_level: u8,
    rng_seed: u64,
) -> Option<Vec<(u32, u8)>> {
    let (crop, age) = inspect_crop_state(state_id)?;
    let mature = age >= crop.max_age();
    let fortune_bonus = if fortune_level > 0 {
        ((rng_seed % (u64::from(fortune_level) + 2)) as u8).min(fortune_level + 1)
    } else {
        0
    };
    let mut out = Vec::new();
    match crop {
        CropKind::Wheat => {
            if mature {
                out.push((item_id::WHEAT, 1));
                let seeds = (1 + ((rng_seed >> 8) % 3) as u8 + fortune_bonus).min(6);
                out.push((item_id::WHEAT_SEEDS, seeds));
            } else {
                out.push((item_id::WHEAT_SEEDS, 1));
            }
        }
        CropKind::Carrots => {
            let cnt = if mature {
                (2 + ((rng_seed >> 8) % 3) as u8 + fortune_bonus).min(7)
            } else {
                1
            };
            out.push((item_id::CARROT, cnt));
        }
        CropKind::Potatoes => {
            let cnt = if mature {
                (2 + ((rng_seed >> 8) % 3) as u8 + fortune_bonus).min(7)
            } else {
                1
            };
            out.push((item_id::POTATO, cnt));
        }
        CropKind::Beetroots => {
            if mature {
                out.push((item_id::BEETROOT, 1));
                let seeds = (1 + ((rng_seed >> 8) % 3) as u8 + fortune_bonus).min(6);
                out.push((item_id::BEETROOT_SEEDS, seeds));
            } else {
                out.push((item_id::BEETROOT_SEEDS, 1));
            }
        }
    }
    Some(out)
}

/// Vanilla Fortune multiplier for ore drops (`Fortune I..=III`).
pub fn apply_fortune_ore_count(
    base_count: u8,
    block_key: &str,
    fortune_level: u8,
    rng_seed: u64,
) -> u8 {
    if fortune_level == 0 {
        return base_count;
    }
    let affected = matches!(
        block_key,
        "minecraft:coal_ore"
            | "minecraft:deepslate_coal_ore"
            | "minecraft:diamond_ore"
            | "minecraft:deepslate_diamond_ore"
            | "minecraft:emerald_ore"
            | "minecraft:deepslate_emerald_ore"
            | "minecraft:lapis_ore"
            | "minecraft:deepslate_lapis_ore"
            | "minecraft:redstone_ore"
            | "minecraft:deepslate_redstone_ore"
            | "minecraft:iron_ore"
            | "minecraft:deepslate_iron_ore"
            | "minecraft:gold_ore"
            | "minecraft:deepslate_gold_ore"
            | "minecraft:copper_ore"
            | "minecraft:deepslate_copper_ore"
    );
    if !affected {
        return base_count;
    }
    let roll = (rng_seed % (u64::from(fortune_level) + 2)) as i32;
    let mult = (roll).max(1) as u8;
    base_count.saturating_mul(mult).min(64)
}

/// Vanilla XP orb points dropped when mining ores without `Silk Touch`.
pub fn ore_mining_xp(block_key: &str, silk_touch: bool) -> i32 {
    if silk_touch {
        return 0;
    }
    match block_key {
        "minecraft:coal_ore" | "minecraft:deepslate_coal_ore" => 1,
        "minecraft:lapis_ore" | "minecraft:deepslate_lapis_ore" => 3,
        "minecraft:redstone_ore" | "minecraft:deepslate_redstone_ore" => 3,
        "minecraft:diamond_ore" | "minecraft:deepslate_diamond_ore" => 5,
        "minecraft:emerald_ore" | "minecraft:deepslate_emerald_ore" => 5,
        _ => 0,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hoe_tilling_crop_planting_bonemeal_and_fortune_harvest_work() {
        let dirt = default_state::DIRT;
        let air = default_state::AIR;
        let water = generated_blocks::default_state_by_name("minecraft:water").unwrap();

        let tilled = try_till_with_hoe((0, 64, 0), |x, y, z| {
            if (x, y, z) == (0, 64, 0) {
                dirt
            } else if (x, y, z) == (2, 64, 0) {
                water
            } else {
                air
            }
        })
        .expect("till dirt near water");
        assert_eq!(farmland_moisture(tilled), Some(7));

        let (crop_pos, wheat_0) = try_plant_crop(item_id::WHEAT_SEEDS, (0, 64, 0), 1, |x, y, z| {
            if (x, y, z) == (0, 64, 0) { tilled } else { air }
        })
        .expect("plant wheat");
        assert_eq!(crop_pos, (0, 65, 0));
        assert_eq!(inspect_crop_state(wheat_0), Some((CropKind::Wheat, 0)));

        let grown = apply_bone_meal_to_crop(wheat_0, 3).expect("bone meal grows wheat");
        let (_, new_age) = inspect_crop_state(grown).unwrap();
        assert!(new_age >= 2);

        let mature = CropKind::Wheat.state_with_age(7).unwrap();
        let drops = crop_harvest_drops(mature, 3, 0x0203).unwrap();
        assert_eq!(drops[0], (item_id::WHEAT, 1));
        assert!(drops[1].0 == item_id::WHEAT_SEEDS && drops[1].1 >= 2);
        assert_eq!(ore_mining_xp("minecraft:diamond_ore", false), 5);
        assert_eq!(ore_mining_xp("minecraft:diamond_ore", true), 0);
    }
}
