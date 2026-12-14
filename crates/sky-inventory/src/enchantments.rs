//! Clean-room Vanilla MC `26.3` (`777`) Enchantment registry IDs, Enchanting Table offer
//! calculation (`0..=15` bookshelves, deterministic player seed), Anvil combining/repair/rename,
//! and Grindstone disenchanting & XP refund engine.

use crate::item_stack::{ItemStack, ToolCategory};
use sky_data::generated_items::id as item_id;

/// Official MC `26.3` `minecraft:enchantment` synchronized registry IDs (`0..=42`).
pub mod ench_id {
    pub const AQUA_AFFINITY: u8 = 0;
    pub const BANE_OF_ARTHROPODS: u8 = 1;
    pub const BINDING_CURSE: u8 = 2;
    pub const BLAST_PROTECTION: u8 = 3;
    pub const BREACH: u8 = 4;
    pub const CHANNELING: u8 = 5;
    pub const DENSITY: u8 = 6;
    pub const DEPTH_STRIDER: u8 = 7;
    pub const EFFICIENCY: u8 = 8;
    pub const FEATHER_FALLING: u8 = 9;
    pub const FIRE_ASPECT: u8 = 10;
    pub const FIRE_PROTECTION: u8 = 11;
    pub const FLAME: u8 = 12;
    pub const FORTUNE: u8 = 13;
    pub const FROST_WALKER: u8 = 14;
    pub const IMPALING: u8 = 15;
    pub const INFINITY: u8 = 16;
    pub const KNOCKBACK: u8 = 17;
    pub const LOOTING: u8 = 18;
    pub const LOYALTY: u8 = 19;
    pub const LUCK_OF_THE_SEA: u8 = 20;
    pub const LUNGE: u8 = 21;
    pub const LURE: u8 = 22;
    pub const MENDING: u8 = 23;
    pub const MULTISHOT: u8 = 24;
    pub const PIERCING: u8 = 25;
    pub const POWER: u8 = 26;
    pub const PROJECTILE_PROTECTION: u8 = 27;
    pub const PROTECTION: u8 = 28;
    pub const PUNCH: u8 = 29;
    pub const QUICK_CHARGE: u8 = 30;
    pub const RESPIRATION: u8 = 31;
    pub const RIPTIDE: u8 = 32;
    pub const SHARPNESS: u8 = 33;
    pub const SILK_TOUCH: u8 = 34;
    pub const SMITE: u8 = 35;
    pub const SOUL_SPEED: u8 = 36;
    pub const SWEEPING_EDGE: u8 = 37;
    pub const SWIFT_SNEAK: u8 = 38;
    pub const THORNS: u8 = 39;
    pub const UNBREAKING: u8 = 40;
    pub const VANISHING_CURSE: u8 = 41;
    pub const WIND_BURST: u8 = 42;
}

/// Core Survival enchantments supported in Phase 18 enchanting table & combat/mining/farming logic.
pub const CORE_TABLE_ENCHANTMENTS: &[u8] = &[
    ench_id::EFFICIENCY,
    ench_id::FORTUNE,
    ench_id::SILK_TOUCH,
    ench_id::UNBREAKING,
    ench_id::SHARPNESS,
    ench_id::PROTECTION,
    ench_id::POWER,
    ench_id::FEATHER_FALLING,
];

pub const fn enchantment_max_level(id: u8) -> u8 {
    match id {
        ench_id::EFFICIENCY | ench_id::SHARPNESS | ench_id::POWER => 5,
        ench_id::PROTECTION
        | ench_id::FEATHER_FALLING
        | ench_id::BLAST_PROTECTION
        | ench_id::FIRE_PROTECTION
        | ench_id::PROJECTILE_PROTECTION => 4,
        ench_id::FORTUNE | ench_id::UNBREAKING | ench_id::LOOTING | ench_id::THORNS => 3,
        ench_id::KNOCKBACK | ench_id::FIRE_ASPECT | ench_id::PUNCH => 2,
        ench_id::SILK_TOUCH
        | ench_id::MENDING
        | ench_id::INFINITY
        | ench_id::FLAME
        | ench_id::BINDING_CURSE
        | ench_id::VANISHING_CURSE => 1,
        _ => 1,
    }
}

pub const fn is_curse_enchantment(id: u8) -> bool {
    matches!(id, ench_id::BINDING_CURSE | ench_id::VANISHING_CURSE)
}

pub const fn is_treasure_enchantment(id: u8) -> bool {
    matches!(
        id,
        ench_id::MENDING
            | ench_id::FROST_WALKER
            | ench_id::SOUL_SPEED
            | ench_id::SWIFT_SNEAK
            | ench_id::BINDING_CURSE
            | ench_id::VANISHING_CURSE
            | ench_id::WIND_BURST
    )
}

pub const fn enchantment_weight(id: u8) -> u32 {
    match id {
        ench_id::EFFICIENCY | ench_id::SHARPNESS | ench_id::PROTECTION | ench_id::POWER => 10,
        ench_id::UNBREAKING | ench_id::FEATHER_FALLING => 5,
        ench_id::FORTUNE | ench_id::MENDING => 2,
        ench_id::SILK_TOUCH => 1,
        _ => 2,
    }
}

/// Vanilla anvil cost multiplier per level (`item_mult`, `book_mult`).
pub const fn anvil_cost_multiplier(id: u8) -> (i32, i32) {
    match id {
        ench_id::EFFICIENCY | ench_id::SHARPNESS | ench_id::PROTECTION | ench_id::POWER => (1, 1),
        ench_id::UNBREAKING | ench_id::FEATHER_FALLING => (2, 1),
        ench_id::FORTUNE | ench_id::MENDING => (4, 2),
        ench_id::SILK_TOUCH => (8, 4),
        _ => (2, 1),
    }
}

/// Minimum & maximum modified enchanting power for `(id, level)` (Vanilla enchanting table curves).
pub const fn enchantment_power_range(id: u8, level: u8) -> (i32, i32) {
    let l = level as i32;
    match id {
        ench_id::EFFICIENCY => (1 + 10 * (l - 1), 51 + 10 * (l - 1)),
        ench_id::SHARPNESS => (1 + 11 * (l - 1), 21 + 11 * (l - 1)),
        ench_id::PROTECTION => (1 + 11 * (l - 1), 12 + 11 * (l - 1)),
        ench_id::FEATHER_FALLING => (5 + 6 * (l - 1), 11 + 6 * (l - 1)),
        ench_id::POWER => (1 + 10 * (l - 1), 16 + 10 * (l - 1)),
        ench_id::UNBREAKING => (5 + 8 * (l - 1), 55 + 8 * (l - 1)),
        ench_id::FORTUNE => (15 + 9 * (l - 1), 65 + 9 * (l - 1)),
        ench_id::SILK_TOUCH => (15, 65),
        ench_id::MENDING => (25, 75),
        _ => (10 * l, 30 + 10 * l),
    }
}

pub const fn enchantments_compatible(a: u8, b: u8) -> bool {
    if a == b {
        return true;
    }
    if (a == ench_id::FORTUNE && b == ench_id::SILK_TOUCH)
        || (a == ench_id::SILK_TOUCH && b == ench_id::FORTUNE)
    {
        return false;
    }
    if matches!(
        a,
        ench_id::PROTECTION
            | ench_id::FIRE_PROTECTION
            | ench_id::BLAST_PROTECTION
            | ench_id::PROJECTILE_PROTECTION
    ) && matches!(
        b,
        ench_id::PROTECTION
            | ench_id::FIRE_PROTECTION
            | ench_id::BLAST_PROTECTION
            | ench_id::PROJECTILE_PROTECTION
    ) {
        return false;
    }
    if matches!(
        a,
        ench_id::SHARPNESS | ench_id::SMITE | ench_id::BANE_OF_ARTHROPODS
    ) && matches!(
        b,
        ench_id::SHARPNESS | ench_id::SMITE | ench_id::BANE_OF_ARTHROPODS
    ) {
        return false;
    }
    true
}

pub fn enchantment_name(id: u8) -> &'static str {
    match id {
        ench_id::EFFICIENCY => "efficiency",
        ench_id::FEATHER_FALLING => "feather_falling",
        ench_id::FORTUNE => "fortune",
        ench_id::MENDING => "mending",
        ench_id::POWER => "power",
        ench_id::PROTECTION => "protection",
        ench_id::SHARPNESS => "sharpness",
        ench_id::SILK_TOUCH => "silk_touch",
        ench_id::UNBREAKING => "unbreaking",
        _ => "unknown",
    }
}

pub fn enchantment_from_name(name: &str) -> Option<u8> {
    let s = name
        .trim()
        .strip_prefix("minecraft:")
        .unwrap_or(name.trim());
    match s.to_ascii_lowercase().as_str() {
        "efficiency" => Some(ench_id::EFFICIENCY),
        "feather_falling" => Some(ench_id::FEATHER_FALLING),
        "fortune" => Some(ench_id::FORTUNE),
        "mending" => Some(ench_id::MENDING),
        "power" => Some(ench_id::POWER),
        "protection" => Some(ench_id::PROTECTION),
        "sharpness" => Some(ench_id::SHARPNESS),
        "silk_touch" => Some(ench_id::SILK_TOUCH),
        "unbreaking" => Some(ench_id::UNBREAKING),
        _ => None,
    }
}

/// Vanilla material enchantability value (`0` = not enchantable on an enchanting table).
pub fn item_enchantability(stack: ItemStack) -> i32 {
    if stack.is_empty() {
        return 0;
    }
    if stack.item_id == item_id::BOOK {
        return 1;
    }
    if stack.item_id == item_id::BOW {
        return 1;
    }
    if stack.item_id == item_id::SHEARS || stack.item_id == item_id::SHIELD {
        return 0;
    }
    let Some(k) = stack.key() else {
        return 0;
    };
    let short = k.strip_prefix("minecraft:").unwrap_or(k);
    if let Some((_, _)) = stack.armor_slot_and_defense() {
        if short.starts_with("leather_") {
            return 15;
        }
        if short.starts_with("chainmail_") {
            return 12;
        }
        if short.starts_with("iron_") {
            return 9;
        }
        if short.starts_with("golden_") {
            return 25;
        }
        if short.starts_with("diamond_") {
            return 10;
        }
        if short.starts_with("netherite_") {
            return 15;
        }
    }
    let (cat, _) = stack.tool_category_and_tier();
    if cat != ToolCategory::None {
        if short.starts_with("wooden_") {
            return 15;
        }
        if short.starts_with("stone_") {
            return 5;
        }
        if short.starts_with("iron_") {
            return 14;
        }
        if short.starts_with("golden_") {
            return 22;
        }
        if short.starts_with("diamond_") {
            return 10;
        }
        if short.starts_with("netherite_") {
            return 15;
        }
    }
    0
}

/// Checks whether enchantment `ench` can legally be applied to `stack` (`allow_anvil_secondary` includes Mending/books/shears).
pub fn enchantment_applies_to_item(
    ench: u8,
    stack: ItemStack,
    allow_anvil_secondary: bool,
) -> bool {
    if stack.is_empty() {
        return false;
    }
    if stack.item_id == item_id::BOOK || stack.item_id == item_id::ENCHANTED_BOOK {
        return allow_anvil_secondary || !is_treasure_enchantment(ench);
    }
    let (cat, _) = stack.tool_category_and_tier();
    let armor = stack.armor_slot_and_defense();
    let is_mining_tool = matches!(
        cat,
        ToolCategory::Pickaxe | ToolCategory::Axe | ToolCategory::Shovel | ToolCategory::Hoe
    );
    let is_sword = cat == ToolCategory::Sword;
    let is_bow = stack.item_id == item_id::BOW;
    let is_damageable = stack.max_durability().is_some();

    match ench {
        ench_id::EFFICIENCY => {
            is_mining_tool || (allow_anvil_secondary && cat == ToolCategory::Shears)
        }
        ench_id::FORTUNE | ench_id::SILK_TOUCH => is_mining_tool,
        ench_id::SHARPNESS => is_sword || (allow_anvil_secondary && cat == ToolCategory::Axe),
        ench_id::PROTECTION => armor.is_some(),
        ench_id::FEATHER_FALLING => armor.is_some_and(|(slot, _)| slot == 0), // boots only
        ench_id::POWER => is_bow,
        ench_id::UNBREAKING => is_damageable,
        ench_id::MENDING => allow_anvil_secondary && is_damageable,
        _ => false,
    }
}

/// Vanilla enchanting table bookshelf ring check (`5x5x2` perimeter at `y` and `y+1`, requiring
/// air/non-blocking space in the inner `3x3` ring between the table and each bookshelf), capped at `15`.
pub fn count_bookshelves<F>(table_pos: (i32, i32, i32), is_bookshelf_and_clear: F) -> u8
where
    F: Fn((i32, i32, i32), (i32, i32, i32)) -> bool,
{
    let (tx, ty, tz) = table_pos;
    let mut power = 0u8;
    for dz in -2i32..=2 {
        for dx in -2i32..=2 {
            if dx.abs() != 2 && dz.abs() != 2 {
                continue;
            }
            let clear_dx = dx / 2;
            let clear_dz = dz / 2;
            for dy in 0..=1 {
                let shelf_pos = (tx + dx, ty + dy, tz + dz);
                let gap_pos = (tx + clear_dx, ty + dy, tz + clear_dz);
                if is_bookshelf_and_clear(shelf_pos, gap_pos) {
                    power = power.saturating_add(1).min(15);
                }
            }
        }
    }
    power
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct SplitRng(u64);

impl SplitRng {
    fn new(seed: u64) -> Self {
        Self(seed ^ 0x9E37_79B9_7F4A_7C15)
    }

    fn next_u64(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }

    fn next_usize(&mut self, bound: usize) -> usize {
        if bound <= 1 {
            0
        } else {
            (self.next_u64() as usize) % bound
        }
    }

    fn next_i32(&mut self, bound: i32) -> i32 {
        if bound <= 1 {
            0
        } else {
            (self.next_u64() % (bound as u64)) as i32
        }
    }

    fn next_f32(&mut self) -> f32 {
        ((self.next_u64() >> 40) as f32) / ((1u32 << 24) as f32)
    }
}

/// Container data snapshot for an Enchanting Table window (`CONTAINER_SET_DATA` indices `0..=9`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EnchantingOffers {
    pub costs: [i16; 3],
    pub seed_hint: i16,
    pub clue_enchants: [i16; 3],
    pub clue_levels: [i16; 3],
}

impl Default for EnchantingOffers {
    fn default() -> Self {
        Self {
            costs: [0; 3],
            seed_hint: 0,
            clue_enchants: [-1; 3],
            clue_levels: [-1; 3],
        }
    }
}

impl EnchantingOffers {
    pub fn to_data_slots(self) -> [(i16, i16); 10] {
        [
            (0, self.costs[0]),
            (1, self.costs[1]),
            (2, self.costs[2]),
            (3, self.seed_hint),
            (4, self.clue_enchants[0]),
            (5, self.clue_enchants[1]),
            (6, self.clue_enchants[2]),
            (7, self.clue_levels[0]),
            (8, self.clue_levels[1]),
            (9, self.clue_levels[2]),
        ]
    }
}

/// Computes Vanilla MC `26.3` deterministic Enchanting Table offers for `(player_seed, bookshelves, item)`.
pub fn compute_enchant_offers(
    player_seed: i32,
    bookshelves: u8,
    stack: ItemStack,
) -> EnchantingOffers {
    let mut offers = EnchantingOffers {
        seed_hint: (player_seed & 0xFFFF) as i16,
        ..Default::default()
    };
    if stack.is_empty() || stack.has_enchantments() {
        return offers;
    }
    let enchantability = item_enchantability(stack);
    if enchantability <= 0 {
        return offers;
    }

    let power = i32::from(bookshelves.min(15));
    let mut rng = SplitRng::new(player_seed as u32 as u64);

    for slot in 0..3 {
        let base = rng.next_i32(8) + 1 + (power >> 1) + rng.next_i32(power + 1);
        let cost = match slot {
            0 => (base / 3).max(1),
            1 => (base * 2) / 3 + 1,
            _ => base.max(power * 2),
        };
        let final_cost = if cost < (slot as i32 + 1) { 0 } else { cost };
        offers.costs[slot] = final_cost as i16;
        if final_cost > 0 {
            let rolled = roll_enchantments_for_slot(player_seed, slot, final_cost, stack);
            if let Some(&(eid, lvl)) = rolled.first() {
                offers.clue_enchants[slot] = i16::from(eid);
                offers.clue_levels[slot] = i16::from(lvl);
            }
        }
    }
    offers
}

/// Deterministically rolls 1..=3 compatible enchantments for `(player_seed, slot, xp_cost, item)`.
pub fn roll_enchantments_for_slot(
    player_seed: i32,
    slot: usize,
    xp_cost: i32,
    stack: ItemStack,
) -> Vec<(u8, u8)> {
    let enchantability = item_enchantability(stack);
    if enchantability <= 0 || xp_cost <= 0 {
        return Vec::new();
    }
    let mut rng = SplitRng::new((player_seed as u32 as u64) ^ ((slot as u64 + 1) * 0x517C_C1B7));

    // Vanilla modified level formula
    let half_ench = (enchantability / 4).max(0) + 1;
    let mut mod_level = xp_cost + 1 + rng.next_i32(half_ench) + rng.next_i32(half_ench);
    let bonus = 1.0 + (rng.next_f32() + rng.next_f32() - 1.0) * 0.15;
    mod_level = ((mod_level as f32) * bonus).round().max(1.0) as i32;

    let mut available: Vec<(u8, u8, u32)> = Vec::new();
    for &eid in CORE_TABLE_ENCHANTMENTS {
        if !enchantment_applies_to_item(eid, stack, false) {
            continue;
        }
        let max_l = enchantment_max_level(eid);
        let mut chosen_l = 0u8;
        for l in (1..=max_l).rev() {
            let (lo, hi) = enchantment_power_range(eid, l);
            if mod_level >= lo && mod_level <= hi {
                chosen_l = l;
                break;
            }
        }
        // Fallback: if high mod_level overshoots top bracket or low undershoots, pick closest valid level
        if chosen_l == 0 {
            let (lo1, _) = enchantment_power_range(eid, 1);
            if mod_level >= lo1 {
                chosen_l = max_l;
            } else if eid == ench_id::EFFICIENCY
                || eid == ench_id::SHARPNESS
                || eid == ench_id::PROTECTION
                || eid == ench_id::POWER
                || eid == ench_id::UNBREAKING
            {
                chosen_l = 1;
            }
        }
        if chosen_l > 0 {
            available.push((eid, chosen_l, enchantment_weight(eid)));
        }
    }

    if available.is_empty() {
        return Vec::new();
    }

    let pick_weighted = |pool: &[(u8, u8, u32)], rng: &mut SplitRng| -> Option<(u8, u8)> {
        let total: u32 = pool.iter().map(|e| e.2).sum();
        if total == 0 {
            return None;
        }
        let mut roll = rng.next_usize(total as usize) as u32;
        for &(eid, lvl, w) in pool {
            if roll < w {
                return Some((eid, lvl));
            }
            roll -= w;
        }
        pool.last().map(|&(eid, lvl, _)| (eid, lvl))
    };

    let mut result = Vec::new();
    if let Some(first) = pick_weighted(&available, &mut rng) {
        result.push(first);
    }

    let mut cur_mod = mod_level;
    while rng.next_i32(50) <= cur_mod && result.len() < 3 {
        let last_id = result.last().map(|&(id, _)| id).unwrap_or(255);
        available.retain(|&(eid, _, _)| eid != last_id && enchantments_compatible(eid, last_id));
        if available.is_empty() {
            break;
        }
        if let Some(extra) = pick_weighted(&available, &mut rng) {
            result.push(extra);
        }
        cur_mod /= 2;
    }

    // Enchanting a plain Book drops 1 random enchantment if > 1 (Vanilla rule)
    if stack.item_id == item_id::BOOK && result.len() > 1 {
        let drop_idx = rng.next_usize(result.len());
        result.remove(drop_idx);
    }

    result
}

/// Output of combining two items & optional custom rename on an Anvil.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AnvilResult {
    pub output: ItemStack,
    pub xp_cost: i32,
    pub right_consumed: u8,
}

/// Computes Vanilla MC `26.3` Anvil combining, material repair, enchanted book application,
/// and renaming (`rename_text` empty keeps/clears name appropriately).
pub fn compute_anvil_output(
    left: ItemStack,
    right: ItemStack,
    rename_text: &str,
    creative_mode: bool,
) -> Option<AnvilResult> {
    if left.is_empty() {
        return None;
    }
    let trimmed_rename = rename_text.trim();
    let mut out = left;
    let mut cost: i32 = 0;
    let mut right_consumed: u8 = 0;
    let mut did_work = false;
    let mut only_rename = true;

    let base_penalty = i32::from(left.repair_cost) + i32::from(right.repair_cost);

    if !right.is_empty() {
        let is_book = right.item_id == item_id::ENCHANTED_BOOK && right.has_enchantments();
        let repair_mat = left.repair_material_item_id();

        if let Some(mat_id) = repair_mat
            && right.item_id == mat_id
            && left.damage > 0
            && let Some(max_dur) = left.max_durability()
        {
            // Material repair: each ingot/diamond restores 25% of max durability (cost +1 per unit)
            let per_unit = (max_dur / 4).max(1);
            let mut dmg = left.damage;
            let mut used = 0u8;
            while dmg > 0 && used < right.count {
                dmg = dmg.saturating_sub(per_unit);
                used += 1;
                cost += 1;
            }
            out.damage = dmg;
            right_consumed = used;
            did_work = used > 0;
            only_rename = false;
        } else if is_book || right.item_id == left.item_id {
            if !is_book && left.count > 1 {
                return None;
            }
            // Same-item durability merge (+12% bonus)
            if !is_book
                && let Some(max_dur) = left.max_durability()
                && (left.damage > 0 || right.damage > 0)
            {
                let left_rem = max_dur.saturating_sub(left.damage);
                let right_rem = max_dur.saturating_sub(right.damage);
                let bonus = (max_dur as u32 * 12) / 100;
                let total_rem = (left_rem as u32 + right_rem as u32 + bonus).min(max_dur as u32);
                let new_dmg = max_dur.saturating_sub(total_rem as u16);
                if new_dmg < left.damage {
                    out.damage = new_dmg;
                    cost += 2;
                    did_work = true;
                }
            }

            // Merge enchantments from `right` into `out`
            let mut any_compatible = false;
            let mut any_incompatible = false;
            for &(eid, r_lvl) in right.enchantments_slice() {
                if !enchantment_applies_to_item(eid, out, true) {
                    continue;
                }
                let conflict = out.enchantments_slice().iter().any(|&(exist_id, _)| {
                    exist_id != eid && !enchantments_compatible(exist_id, eid)
                });
                if conflict {
                    any_incompatible = true;
                    cost += 1;
                    continue;
                }
                any_compatible = true;
                let cur_lvl = out.enchantment_level(eid);
                let max_l = enchantment_max_level(eid);
                let next_lvl = if cur_lvl == r_lvl && cur_lvl < max_l {
                    cur_lvl + 1
                } else {
                    cur_lvl.max(r_lvl).min(max_l)
                };
                if next_lvl != cur_lvl {
                    out.add_enchantment(eid, next_lvl);
                    did_work = true;
                }
                let (item_mult, book_mult) = anvil_cost_multiplier(eid);
                let mult = if is_book { book_mult } else { item_mult };
                cost += i32::from(next_lvl) * mult;
            }
            if any_incompatible && !any_compatible && !did_work {
                return None;
            }
            if did_work {
                right_consumed = 1;
                only_rename = false;
            }
        } else {
            return None;
        }
    }

    // Custom renaming (+1 XP level)
    let cur_name = left.custom_name_str().unwrap_or("");
    if !trimmed_rename.is_empty() && trimmed_rename != cur_name {
        out.set_custom_name(trimmed_rename);
        cost += 1;
        did_work = true;
    } else if trimmed_rename.is_empty() && !cur_name.is_empty() {
        out.clear_custom_name();
        cost += 1;
        did_work = true;
    }

    if !did_work {
        return None;
    }

    let mut total_cost = base_penalty + cost;
    if only_rename && total_cost >= 40 {
        total_cost = 39;
    }
    if total_cost <= 0 {
        total_cost = 1;
    }
    if !creative_mode && total_cost >= 40 {
        // Too Expensive!
        return None;
    }

    if !only_rename {
        let prev_max = left.repair_cost.max(right.repair_cost);
        out.repair_cost = prev_max.saturating_mul(2).saturating_add(1).min(63);
    }

    Some(AnvilResult {
        output: out,
        xp_cost: total_cost,
        right_consumed,
    })
}

/// Output of disenchanting or repairing items on a Grindstone.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GrindstoneResult {
    pub output: ItemStack,
    pub xp_refund: i32,
}

/// Computes Vanilla MC `26.3` Grindstone disenchantment + durability merge (+5% bonus) & XP refund.
pub fn compute_grindstone_output(top: ItemStack, bottom: ItemStack) -> Option<GrindstoneResult> {
    if top.is_empty() && bottom.is_empty() {
        return None;
    }

    let calc_xp = |st: ItemStack| -> i32 {
        let mut min_xp = 0i32;
        for &(eid, lvl) in st.enchantments_slice() {
            if !is_curse_enchantment(eid) {
                let (lo, _) = enchantment_power_range(eid, lvl);
                min_xp += lo.max(1);
            }
        }
        if min_xp == 0 {
            0
        } else {
            // Vanilla refunds random in [ceil(min_xp / 2), min_xp] -> deterministic midpoint
            ((min_xp + 1) / 2 + min_xp) / 2
        }
    };

    if !top.is_empty() && !bottom.is_empty() {
        // Must be identical damageable items to merge on a Grindstone
        if top.item_id != bottom.item_id {
            return None;
        }
        let max_dur = top.max_durability()?;
        let rem_a = max_dur.saturating_sub(top.damage) as u32;
        let rem_b = max_dur.saturating_sub(bottom.damage) as u32;
        let bonus = (max_dur as u32 * 5) / 100;
        let total_rem = (rem_a + rem_b + bonus).min(max_dur as u32);
        let new_dmg = max_dur.saturating_sub(total_rem as u16);

        let mut out = ItemStack::with_damage(top.item_id, 1, new_dmg);
        // Preserve only curses
        for &(eid, lvl) in top
            .enchantments_slice()
            .iter()
            .chain(bottom.enchantments_slice())
        {
            if is_curse_enchantment(eid) {
                out.add_enchantment(eid, lvl);
            }
        }
        let xp_refund = calc_xp(top) + calc_xp(bottom);
        return Some(GrindstoneResult {
            output: out,
            xp_refund,
        });
    }

    // Single item: must have at least one non-curse enchantment
    let single = if !top.is_empty() { top } else { bottom };
    let has_removable = single
        .enchantments_slice()
        .iter()
        .any(|&(eid, _)| !is_curse_enchantment(eid));
    if !has_removable {
        return None;
    }
    let xp_refund = calc_xp(single);
    let mut out = if single.item_id == item_id::ENCHANTED_BOOK {
        ItemStack::new(item_id::BOOK, 1)
    } else {
        let mut copy = single;
        copy.clear_non_curse_enchantments();
        copy.repair_cost = 0;
        copy
    };
    out.repair_cost = 0;
    Some(GrindstoneResult {
        output: out,
        xp_refund,
    })
}
