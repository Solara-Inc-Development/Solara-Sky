//! Data-driven Vanilla MC `26.3` block hardness, tool category/tier harvest gating,
//! per-tick mining speed math, and `0..=9` crack-stage calculation.

use crate::generated_blocks;
use sky_protocol::generated_registries::VANILLA_NETWORK_TAGS;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HarvestTool {
    None,
    Pickaxe,
    Axe,
    Shovel,
    Hoe,
    Sword,
    Shears,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum HarvestTier {
    None = 0,
    WoodOrGold = 1,
    Stone = 2,
    Iron = 3,
    Diamond = 4,
    Netherite = 5,
}

fn block_in_tag(block_reg_id: i32, tag_name: &str) -> bool {
    let Some((_, block_tags)) = VANILLA_NETWORK_TAGS
        .iter()
        .find(|&&(reg, _)| reg == "minecraft:block")
    else {
        return false;
    };
    block_tags
        .iter()
        .find(|&&(t, _)| t == tag_name)
        .is_some_and(|(_, ids)| ids.contains(&block_reg_id))
}

/// Resolves the `BLOCK_RANGES` index (= `minecraft:block` registry ID) for `state_id`.
pub fn block_registry_id_by_state(state_id: u32) -> Option<(usize, &'static str)> {
    let idx = generated_blocks::BLOCK_RANGES.partition_point(|r| r.min_state_id <= state_id);
    if idx == 0 {
        return None;
    }
    let candidate = &generated_blocks::BLOCK_RANGES[idx - 1];
    (state_id <= candidate.max_state_id).then_some((idx - 1, candidate.name))
}

/// Returns `Some(hardness)` for breakable blocks (`0.0` = instant), or `None` if unbreakable in Survival (`bedrock`, `barrier`, etc.).
pub fn block_hardness(state_id: u32) -> Option<f32> {
    let (_, name) = block_registry_id_by_state(state_id)?;
    let short = name.strip_prefix("minecraft:").unwrap_or(name);
    match short {
        "air" | "cave_air" | "void_air" | "water" | "lava" => None,
        "bedrock" | "barrier" | "end_portal_frame" | "command_block" | "structure_block" => None,
        "torch" | "wall_torch" | "short_grass" | "tall_grass" | "dandelion" | "poppy"
        | "sugar_cane" | "dead_bush" | "fire" | "wheat" | "carrots" | "potatoes" | "beetroots" => {
            Some(0.0)
        }
        "oak_leaves" | "spruce_leaves" | "birch_leaves" | "red_bed" | "white_bed" => Some(0.2),
        "glass" | "glowstone" => Some(0.3),
        "ladder" | "cactus" => Some(0.4),
        "dirt" | "sand" | "red_sand" | "snow_block" | "coarse_dirt" => Some(0.5),
        "grass_block" | "gravel" | "clay" | "farmland" => Some(0.6),
        "white_wool" | "red_wool" | "sandstone" => Some(0.8),
        "stone" | "granite" | "diorite" | "andesite" | "bookshelf" => Some(1.5),
        "cobblestone" | "mossy_cobblestone" | "oak_planks" | "spruce_planks" | "birch_planks"
        | "oak_log" | "spruce_log" | "birch_log" | "oak_fence" | "grindstone" => Some(2.0),
        "crafting_table" | "chest" => Some(2.5),
        "deepslate" | "coal_ore" | "iron_ore" | "gold_ore" | "diamond_ore" | "lapis_ore"
        | "redstone_ore" | "emerald_ore" | "copper_ore" | "oak_door" => Some(3.0),
        "furnace" | "blast_furnace" | "smoker" => Some(3.5),
        "deepslate_coal_ore"
        | "deepslate_iron_ore"
        | "deepslate_gold_ore"
        | "deepslate_diamond_ore"
        | "deepslate_lapis_ore"
        | "deepslate_redstone_ore"
        | "deepslate_emerald_ore"
        | "deepslate_copper_ore" => Some(4.5),
        "iron_block" | "diamond_block" | "raw_iron_block" | "raw_gold_block"
        | "enchanting_table" | "anvil" | "chipped_anvil" | "damaged_anvil" => Some(5.0),
        "obsidian" | "crying_obsidian" | "netherite_block" => Some(50.0),
        _ => {
            if short.contains("deepslate_") && short.ends_with("_ore") {
                Some(4.5)
            } else if short.ends_with("_ore") {
                Some(3.0)
            } else if short.ends_with("_leaves") || short.ends_with("_bed") {
                Some(0.2)
            } else if short.ends_with("_log") || short.ends_with("_planks") {
                Some(2.0)
            } else {
                Some(1.5)
            }
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BlockHarvestSpec {
    pub preferred_tool: HarvestTool,
    pub min_tier: HarvestTier,
    pub requires_correct_tool_for_drops: bool,
}

/// Resolves preferred tool category, minimum tier, and whether drops require the right tool,
/// backed directly by Mojang's generated `VANILLA_NETWORK_TAGS` (`mineable/*` & `needs_*_tool`).
pub fn block_harvest_spec(state_id: u32) -> BlockHarvestSpec {
    let Some((reg_id, name)) = block_registry_id_by_state(state_id) else {
        return BlockHarvestSpec {
            preferred_tool: HarvestTool::None,
            min_tier: HarvestTier::None,
            requires_correct_tool_for_drops: false,
        };
    };
    let bid = reg_id as i32;
    let preferred_tool = if block_in_tag(bid, "minecraft:mineable/pickaxe") {
        HarvestTool::Pickaxe
    } else if block_in_tag(bid, "minecraft:mineable/axe") {
        HarvestTool::Axe
    } else if block_in_tag(bid, "minecraft:mineable/shovel") {
        HarvestTool::Shovel
    } else if block_in_tag(bid, "minecraft:mineable/hoe") {
        HarvestTool::Hoe
    } else if name.ends_with("_wool") || name.ends_with("_leaves") {
        HarvestTool::Shears
    } else {
        HarvestTool::None
    };

    let min_tier = if block_in_tag(bid, "minecraft:needs_diamond_tool") {
        HarvestTier::Diamond
    } else if block_in_tag(bid, "minecraft:needs_iron_tool") {
        HarvestTier::Iron
    } else if block_in_tag(bid, "minecraft:needs_stone_tool") {
        HarvestTier::Stone
    } else if preferred_tool == HarvestTool::Pickaxe {
        HarvestTier::WoodOrGold
    } else {
        HarvestTier::None
    };

    let requires_correct_tool_for_drops =
        min_tier >= HarvestTier::Stone || preferred_tool == HarvestTool::Pickaxe;

    BlockHarvestSpec {
        preferred_tool,
        min_tier,
        requires_correct_tool_for_drops,
    }
}

/// Checks whether a player holding `(tool, tier)` harvests block drops from `state_id` in Survival.
pub fn can_harvest_block(state_id: u32, held_tool: HarvestTool, held_tier: HarvestTier) -> bool {
    if block_hardness(state_id).is_none() {
        return false;
    }
    let spec = block_harvest_spec(state_id);
    if !spec.requires_correct_tool_for_drops {
        return true;
    }
    held_tool == spec.preferred_tool && held_tier >= spec.min_tier
}

/// Computes Vanilla per-tick (`50 ms`) mining progress increment (`0.0..=1.0+`),
/// including `Efficiency` enchantment (`+(level^2 + 1)` speed bonus on matching tool).
pub fn mining_progress_per_tick(
    state_id: u32,
    held_tool: HarvestTool,
    held_tier: HarvestTier,
    tool_speed: f32,
    on_ground: bool,
    in_water: bool,
) -> Option<f32> {
    mining_progress_per_tick_enchanted(
        state_id, held_tool, held_tier, tool_speed, 0, on_ground, in_water,
    )
}

pub fn mining_progress_per_tick_enchanted(
    state_id: u32,
    held_tool: HarvestTool,
    held_tier: HarvestTier,
    tool_speed: f32,
    efficiency_level: u8,
    on_ground: bool,
    in_water: bool,
) -> Option<f32> {
    let hardness = block_hardness(state_id)?;
    if hardness <= 0.0 {
        return Some(1.0);
    }
    let spec = block_harvest_spec(state_id);
    let mut speed = if spec.preferred_tool != HarvestTool::None && held_tool == spec.preferred_tool
    {
        let mut s = tool_speed.max(1.0);
        if efficiency_level > 0 {
            let e = f32::from(efficiency_level);
            s += e * e + 1.0;
        }
        s
    } else if held_tool == HarvestTool::Sword
        && block_registry_id_by_state(state_id).is_some_and(|(_, n)| n.ends_with("_leaves"))
    {
        1.5
    } else {
        1.0
    };
    if in_water {
        speed *= 0.2;
    }
    if !on_ground {
        speed *= 0.2;
    }
    let harvestable = !spec.requires_correct_tool_for_drops
        || (held_tool == spec.preferred_tool && held_tier >= spec.min_tier);
    let divisor = if harvestable { 30.0 } else { 100.0 };
    Some(speed / hardness / divisor)
}

/// Expected number of `20 TPS` ticks required to break `state_id` (`None` if unbreakable).
pub fn expected_break_ticks(
    state_id: u32,
    held_tool: HarvestTool,
    held_tier: HarvestTier,
    tool_speed: f32,
    on_ground: bool,
    in_water: bool,
) -> Option<u32> {
    expected_break_ticks_enchanted(
        state_id, held_tool, held_tier, tool_speed, 0, on_ground, in_water,
    )
}

pub fn expected_break_ticks_enchanted(
    state_id: u32,
    held_tool: HarvestTool,
    held_tier: HarvestTier,
    tool_speed: f32,
    efficiency_level: u8,
    on_ground: bool,
    in_water: bool,
) -> Option<u32> {
    let inc = mining_progress_per_tick_enchanted(
        state_id,
        held_tool,
        held_tier,
        tool_speed,
        efficiency_level,
        on_ground,
        in_water,
    )?;
    if inc >= 1.0 {
        Some(0)
    } else {
        Some((1.0 / inc).ceil() as u32)
    }
}

/// Converts normalized mining progress (`0.0..1.0`) into Vanilla crack stage `0..=9`.
#[inline]
pub fn crack_stage_from_progress(progress: f32) -> Option<u8> {
    if progress <= 0.0 || progress >= 1.0 {
        None
    } else {
        Some(((progress * 10.0).floor() as u8).min(9))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn diamond_ore_requires_iron_pickaxe_and_bedrock_is_unbreakable() {
        let bedrock = generated_blocks::default_state::BEDROCK;
        assert_eq!(block_hardness(bedrock), None);
        assert!(!can_harvest_block(
            bedrock,
            HarvestTool::Pickaxe,
            HarvestTier::Netherite
        ));

        let diamond_ore =
            generated_blocks::default_state_by_name("minecraft:diamond_ore").expect("diamond_ore");
        assert!(!can_harvest_block(
            diamond_ore,
            HarvestTool::None,
            HarvestTier::None
        ));
        assert!(!can_harvest_block(
            diamond_ore,
            HarvestTool::Pickaxe,
            HarvestTier::Stone
        ));
        assert!(can_harvest_block(
            diamond_ore,
            HarvestTool::Pickaxe,
            HarvestTier::Iron
        ));
        assert!(can_harvest_block(
            diamond_ore,
            HarvestTool::Pickaxe,
            HarvestTier::Diamond
        ));

        let iron_ticks = expected_break_ticks(
            diamond_ore,
            HarvestTool::Pickaxe,
            HarvestTier::Iron,
            6.0,
            true,
            false,
        )
        .unwrap();
        let hand_ticks = expected_break_ticks(
            diamond_ore,
            HarvestTool::None,
            HarvestTier::None,
            1.0,
            true,
            false,
        )
        .unwrap();
        assert_eq!(iron_ticks, 15); // 3.0 * 30 / 6.0 = 15 ticks (0.75s)
        assert_eq!(hand_ticks, 300); // 3.0 * 100 / 1.0 = 300 ticks (15.0s)
    }
}
