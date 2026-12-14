//! Server-authoritative MC 26.3 (`777`) `SOUND` (`0x77`) and `SOUND_ENTITY` (`0x76`) dispatch.

use crate::world_state::LiveWorld;
use sky_data::generated_sounds::id as sound_id;
use sky_protocol::generated_packets::play::clientbound as s2c;
use sky_protocol::survival::{SoundSource, encode_sound_effect, encode_sound_entity};
use sky_world::generated_blocks;

/// Break, place, and footstep sound registry IDs for a block material family.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BlockSoundGroup {
    pub break_id: u32,
    pub place_id: u32,
    pub step_id: u32,
}

const STONE_SOUNDS: BlockSoundGroup = BlockSoundGroup {
    break_id: sound_id::BLOCK_STONE_BREAK,
    place_id: sound_id::BLOCK_STONE_PLACE,
    step_id: sound_id::BLOCK_STONE_STEP,
};
const GRASS_SOUNDS: BlockSoundGroup = BlockSoundGroup {
    break_id: sound_id::BLOCK_GRASS_BREAK,
    place_id: sound_id::BLOCK_GRASS_PLACE,
    step_id: sound_id::BLOCK_GRASS_STEP,
};
const GRAVEL_SOUNDS: BlockSoundGroup = BlockSoundGroup {
    break_id: sound_id::BLOCK_GRAVEL_BREAK,
    place_id: sound_id::BLOCK_GRAVEL_PLACE,
    step_id: sound_id::BLOCK_GRAVEL_STEP,
};
const SAND_SOUNDS: BlockSoundGroup = BlockSoundGroup {
    break_id: sound_id::BLOCK_SAND_BREAK,
    place_id: sound_id::BLOCK_SAND_PLACE,
    step_id: sound_id::BLOCK_SAND_STEP,
};
const WOOD_SOUNDS: BlockSoundGroup = BlockSoundGroup {
    break_id: sound_id::BLOCK_WOOD_BREAK,
    place_id: sound_id::BLOCK_WOOD_PLACE,
    step_id: sound_id::BLOCK_WOOD_STEP,
};
const GLASS_SOUNDS: BlockSoundGroup = BlockSoundGroup {
    break_id: sound_id::BLOCK_GLASS_BREAK,
    place_id: sound_id::BLOCK_GLASS_PLACE,
    step_id: sound_id::BLOCK_GLASS_STEP,
};
const WOOL_SOUNDS: BlockSoundGroup = BlockSoundGroup {
    break_id: sound_id::BLOCK_WOOL_BREAK,
    place_id: sound_id::BLOCK_WOOL_PLACE,
    step_id: sound_id::BLOCK_WOOL_STEP,
};
const METAL_SOUNDS: BlockSoundGroup = BlockSoundGroup {
    break_id: sound_id::BLOCK_METAL_BREAK,
    place_id: sound_id::BLOCK_METAL_PLACE,
    step_id: sound_id::BLOCK_METAL_STEP,
};
const SNOW_SOUNDS: BlockSoundGroup = BlockSoundGroup {
    break_id: sound_id::BLOCK_SNOW_BREAK,
    place_id: sound_id::BLOCK_SNOW_PLACE,
    step_id: sound_id::BLOCK_SNOW_STEP,
};

/// Resolves the material sound group for a block state ID.
pub fn block_sound_group(state_id: u32) -> BlockSoundGroup {
    let bare = generated_blocks::block_by_state_id(state_id)
        .map(|b| b.name.strip_prefix("minecraft:").unwrap_or(b.name))
        .unwrap_or("");
    sound_group_for_block_name(bare)
}

/// Resolves the material sound group from a bare block name (without `minecraft:` prefix).
pub fn sound_group_for_block_name(bare: &str) -> BlockSoundGroup {
    if bare.contains("grass")
        || bare.contains("dirt")
        || bare == "podzol"
        || bare == "mycelium"
        || bare == "farmland"
        || bare.contains("moss")
        || bare.ends_with("_leaves")
        || bare.ends_with("_sapling")
        || bare == "fern"
        || bare == "large_fern"
        || bare == "dandelion"
        || bare == "poppy"
        || bare == "wheat"
        || bare == "carrots"
        || bare == "potatoes"
        || bare == "beetroots"
        || bare == "sugar_cane"
    {
        GRASS_SOUNDS
    } else if bare == "gravel" || bare == "clay" || bare == "mud" {
        GRAVEL_SOUNDS
    } else if bare.ends_with("sand") && !bare.contains("sandstone") {
        SAND_SOUNDS
    } else if bare.contains("snow") {
        SNOW_SOUNDS
    } else if bare.contains("glass")
        || bare.contains("ice")
        || bare == "glowstone"
        || bare == "sea_lantern"
    {
        GLASS_SOUNDS
    } else if bare.ends_with("_wool") || bare.ends_with("_carpet") || bare.ends_with("_bed") {
        WOOL_SOUNDS
    } else if bare.ends_with("_ore")
        || bare == "stone"
        || bare == "cobblestone"
        || bare.contains("deepslate")
        || bare.contains("granite")
        || bare.contains("diorite")
        || bare.contains("andesite")
        || bare.contains("bricks")
        || bare.contains("furnace")
        || bare == "smoker"
        || bare == "obsidian"
        || bare == "bedrock"
    {
        STONE_SOUNDS
    } else if bare.contains("iron")
        || bare.contains("gold")
        || bare.contains("diamond_block")
        || bare.contains("emerald_block")
        || bare.contains("netherite_block")
        || bare.contains("copper")
        || bare.contains("anvil")
        || bare == "cauldron"
        || bare == "hopper"
        || bare.contains("lantern")
        || bare == "chain"
    {
        METAL_SOUNDS
    } else if bare.contains("planks")
        || bare.ends_with("_log")
        || bare.ends_with("_wood")
        || bare.ends_with("_stem")
        || bare.ends_with("_hyphae")
        || bare.ends_with("_door")
        || bare.ends_with("_trapdoor")
        || bare.ends_with("_fence")
        || bare.ends_with("_fence_gate")
        || bare.contains("chest")
        || bare == "crafting_table"
        || bare == "ladder"
        || bare == "bookshelf"
        || bare == "barrel"
        || bare.contains("sign")
        || bare.contains("torch")
        || bare.ends_with("_stairs")
        || bare.ends_with("_slab")
    {
        WOOD_SOUNDS
    } else {
        STONE_SOUNDS
    }
}

#[inline]
fn next_sound_seed(pos: [f64; 3], id: u32) -> i64 {
    let bits =
        pos[0].to_bits() ^ pos[1].to_bits().rotate_left(17) ^ pos[2].to_bits().rotate_left(33);
    (bits ^ u64::from(id).wrapping_mul(0x9E37_79B9_7F4A_7C15)) as i64
}

pub fn broadcast_pos_sound(
    world: &LiveWorld,
    sound_registry_id: u32,
    source: SoundSource,
    pos: [f64; 3],
    volume: f32,
    pitch: f32,
) {
    world.broadcast_all(
        s2c::SOUND,
        encode_sound_effect(
            sound_registry_id,
            source as i32,
            pos,
            volume,
            pitch,
            next_sound_seed(pos, sound_registry_id),
        ),
    );
}

pub fn broadcast_entity_sound(
    world: &LiveWorld,
    sound_registry_id: u32,
    source: SoundSource,
    entity_id: i32,
    volume: f32,
    pitch: f32,
) {
    world.broadcast_all(
        s2c::SOUND_ENTITY,
        encode_sound_entity(
            sound_registry_id,
            source as i32,
            entity_id,
            volume,
            pitch,
            i64::from(entity_id).wrapping_mul(0x517C_C1B7_2722_0A95) ^ i64::from(sound_registry_id),
        ),
    );
}

pub fn broadcast_block_break_sound(world: &LiveWorld, state_id: u32, pos: (i32, i32, i32)) {
    let grp = block_sound_group(state_id);
    broadcast_pos_sound(
        world,
        grp.break_id,
        SoundSource::Blocks,
        [pos.0 as f64 + 0.5, pos.1 as f64 + 0.5, pos.2 as f64 + 0.5],
        1.0,
        0.8,
    );
}

pub fn broadcast_block_place_sound(world: &LiveWorld, state_id: u32, pos: (i32, i32, i32)) {
    let grp = block_sound_group(state_id);
    broadcast_pos_sound(
        world,
        grp.place_id,
        SoundSource::Blocks,
        [pos.0 as f64 + 0.5, pos.1 as f64 + 0.5, pos.2 as f64 + 0.5],
        1.0,
        0.8,
    );
}

pub fn broadcast_player_step_sound(world: &LiveWorld, below_state: u32, pos: [f64; 3]) {
    let grp = block_sound_group(below_state);
    broadcast_pos_sound(world, grp.step_id, SoundSource::Players, pos, 0.15, 1.0);
}

pub fn broadcast_door_toggle_sound(
    world: &LiveWorld,
    bare_name: &str,
    toggled_state_id: u32,
    pos: (i32, i32, i32),
) {
    let is_open =
        sky_world::generated_blocks::state_property(toggled_state_id, "open") == Some("true");
    let sid = if bare_name == "iron_door" {
        if is_open {
            sound_id::BLOCK_IRON_DOOR_OPEN
        } else {
            sound_id::BLOCK_IRON_DOOR_CLOSE
        }
    } else if is_open {
        sound_id::BLOCK_WOODEN_DOOR_OPEN
    } else {
        sound_id::BLOCK_WOODEN_DOOR_CLOSE
    };
    broadcast_pos_sound(
        world,
        sid,
        SoundSource::Blocks,
        [pos.0 as f64 + 0.5, pos.1 as f64 + 0.5, pos.2 as f64 + 0.5],
        1.0,
        1.0,
    );
}

pub fn broadcast_chest_open_sound(world: &LiveWorld, pos: (i32, i32, i32)) {
    broadcast_pos_sound(
        world,
        sound_id::BLOCK_CHEST_OPEN,
        SoundSource::Blocks,
        [pos.0 as f64 + 0.5, pos.1 as f64 + 0.5, pos.2 as f64 + 0.5],
        0.5,
        1.0,
    );
}

pub fn broadcast_bucket_sound(world: &LiveWorld, held_key: &str, pos: (i32, i32, i32)) {
    let sid = match held_key {
        "minecraft:water_bucket" => sound_id::ITEM_BUCKET_EMPTY,
        "minecraft:lava_bucket" => sound_id::ITEM_BUCKET_EMPTY_LAVA,
        _ => sound_id::ITEM_BUCKET_FILL,
    };
    broadcast_pos_sound(
        world,
        sid,
        SoundSource::Players,
        [pos.0 as f64 + 0.5, pos.1 as f64 + 0.5, pos.2 as f64 + 0.5],
        1.0,
        1.0,
    );
}

pub fn broadcast_eat_sound(world: &LiveWorld, player_eid: i32) {
    broadcast_entity_sound(
        world,
        sound_id::ENTITY_GENERIC_EAT,
        SoundSource::Players,
        player_eid,
        0.8,
        1.0,
    );
}

pub fn broadcast_bow_shoot_sound(world: &LiveWorld, player_eid: i32) {
    broadcast_entity_sound(
        world,
        sound_id::ENTITY_ARROW_SHOOT,
        SoundSource::Players,
        player_eid,
        1.0,
        1.0,
    );
}

pub fn broadcast_arrow_hit_sound(world: &LiveWorld, target_eid: i32) {
    broadcast_entity_sound(
        world,
        sound_id::ENTITY_ARROW_HIT,
        SoundSource::Players,
        target_eid,
        1.0,
        1.2,
    );
}

pub fn broadcast_player_hurt_sound(world: &LiveWorld, player_eid: i32) {
    broadcast_entity_sound(
        world,
        sound_id::ENTITY_PLAYER_HURT,
        SoundSource::Players,
        player_eid,
        1.0,
        1.0,
    );
}

pub fn broadcast_mob_hurt_sound(world: &LiveWorld, mob_eid: i32) {
    broadcast_entity_sound(
        world,
        sound_id::ENTITY_GENERIC_HURT,
        SoundSource::Hostile,
        mob_eid,
        1.0,
        1.0,
    );
}

pub fn broadcast_enchant_sound(world: &LiveWorld, pos: (i32, i32, i32)) {
    broadcast_pos_sound(
        world,
        sound_id::BLOCK_ENCHANTMENT_TABLE_USE,
        SoundSource::Blocks,
        [pos.0 as f64 + 0.5, pos.1 as f64 + 0.5, pos.2 as f64 + 0.5],
        1.0,
        1.0,
    );
}

pub fn broadcast_anvil_use_sound(world: &LiveWorld, pos: (i32, i32, i32)) {
    broadcast_pos_sound(
        world,
        sound_id::BLOCK_ANVIL_USE,
        SoundSource::Blocks,
        [pos.0 as f64 + 0.5, pos.1 as f64 + 0.5, pos.2 as f64 + 0.5],
        1.0,
        1.0,
    );
}

pub fn broadcast_anvil_destroy_sound(world: &LiveWorld, pos: (i32, i32, i32)) {
    broadcast_pos_sound(
        world,
        sound_id::BLOCK_ANVIL_DESTROY,
        SoundSource::Blocks,
        [pos.0 as f64 + 0.5, pos.1 as f64 + 0.5, pos.2 as f64 + 0.5],
        1.0,
        1.0,
    );
}

pub fn broadcast_grindstone_sound(world: &LiveWorld, pos: (i32, i32, i32)) {
    broadcast_pos_sound(
        world,
        sound_id::BLOCK_GRINDSTONE_USE,
        SoundSource::Blocks,
        [pos.0 as f64 + 0.5, pos.1 as f64 + 0.5, pos.2 as f64 + 0.5],
        1.0,
        1.0,
    );
}

pub fn broadcast_xp_pickup_sound(world: &LiveWorld, player_eid: i32) {
    broadcast_entity_sound(
        world,
        sound_id::ENTITY_EXPERIENCE_ORB_PICKUP,
        SoundSource::Players,
        player_eid,
        0.2,
        0.95,
    );
}

pub fn broadcast_levelup_sound(world: &LiveWorld, player_eid: i32) {
    broadcast_entity_sound(
        world,
        sound_id::ENTITY_PLAYER_LEVELUP,
        SoundSource::Players,
        player_eid,
        0.75,
        1.0,
    );
}

pub fn broadcast_hoe_till_sound(world: &LiveWorld, pos: (i32, i32, i32)) {
    broadcast_pos_sound(
        world,
        sound_id::ITEM_HOE_TILL,
        SoundSource::Blocks,
        [pos.0 as f64 + 0.5, pos.1 as f64 + 0.5, pos.2 as f64 + 0.5],
        1.0,
        1.0,
    );
}

pub fn broadcast_crop_plant_sound(world: &LiveWorld, pos: (i32, i32, i32)) {
    broadcast_pos_sound(
        world,
        sound_id::ITEM_CROP_PLANT,
        SoundSource::Blocks,
        [pos.0 as f64 + 0.5, pos.1 as f64 + 0.5, pos.2 as f64 + 0.5],
        1.0,
        1.0,
    );
}

pub fn broadcast_bone_meal_sound(world: &LiveWorld, pos: (i32, i32, i32)) {
    broadcast_pos_sound(
        world,
        sound_id::ITEM_BONE_MEAL_USE,
        SoundSource::Blocks,
        [pos.0 as f64 + 0.5, pos.1 as f64 + 0.5, pos.2 as f64 + 0.5],
        1.0,
        1.0,
    );
}

pub fn broadcast_sheep_shear_sound(world: &LiveWorld, mob_eid: i32) {
    broadcast_entity_sound(
        world,
        sound_id::ENTITY_SHEEP_SHEAR,
        SoundSource::Players,
        mob_eid,
        1.0,
        1.0,
    );
}

pub fn broadcast_drink_sound(world: &LiveWorld, player_eid: i32) {
    broadcast_entity_sound(
        world,
        sound_id::ENTITY_GENERIC_DRINK,
        SoundSource::Players,
        player_eid,
        0.5,
        1.0,
    );
}

pub fn broadcast_potion_throw_sound(world: &LiveWorld, pos: [f64; 3], lingering: bool) {
    let sid = if lingering {
        sound_id::ENTITY_LINGERING_POTION_THROW
    } else {
        sound_id::ENTITY_SPLASH_POTION_THROW
    };
    broadcast_pos_sound(world, sid, SoundSource::Players, pos, 0.5, 0.4);
}

pub fn broadcast_bottle_fill_sound(world: &LiveWorld, pos: (i32, i32, i32)) {
    broadcast_pos_sound(
        world,
        sound_id::ITEM_BOTTLE_FILL,
        SoundSource::Blocks,
        [pos.0 as f64 + 0.5, pos.1 as f64 + 0.5, pos.2 as f64 + 0.5],
        1.0,
        1.0,
    );
}

pub fn broadcast_fishing_cast_sound(world: &LiveWorld, player_eid: i32) {
    broadcast_entity_sound(
        world,
        sound_id::ENTITY_FISHING_BOBBER_THROW,
        SoundSource::Neutral,
        player_eid,
        0.5,
        0.4,
    );
}

pub fn broadcast_fishing_bite_sound(world: &LiveWorld, pos: [f64; 3]) {
    broadcast_pos_sound(
        world,
        sound_id::ENTITY_FISHING_BOBBER_SPLASH,
        SoundSource::Neutral,
        pos,
        0.25,
        1.0,
    );
}

pub fn broadcast_fishing_retrieve_sound(world: &LiveWorld, player_eid: i32) {
    broadcast_entity_sound(
        world,
        sound_id::ENTITY_FISHING_BOBBER_RETRIEVE,
        SoundSource::Neutral,
        player_eid,
        1.0,
        1.0,
    );
}

pub fn broadcast_horse_saddle_sound(world: &LiveWorld, mob_eid: i32) {
    broadcast_entity_sound(
        world,
        sound_id::ENTITY_HORSE_SADDLE,
        SoundSource::Neutral,
        mob_eid,
        0.5,
        1.0,
    );
}

pub fn broadcast_horse_armor_sound(world: &LiveWorld, mob_eid: i32) {
    broadcast_entity_sound(
        world,
        sound_id::ENTITY_HORSE_ARMOR,
        SoundSource::Neutral,
        mob_eid,
        1.0,
        1.0,
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn block_material_sound_groups_match_expected_families() {
        assert_eq!(sound_group_for_block_name("grass_block"), GRASS_SOUNDS);
        assert_eq!(sound_group_for_block_name("oak_planks"), WOOD_SOUNDS);
        assert_eq!(sound_group_for_block_name("oak_door"), WOOD_SOUNDS);
        assert_eq!(sound_group_for_block_name("glass"), GLASS_SOUNDS);
        assert_eq!(sound_group_for_block_name("white_wool"), WOOL_SOUNDS);
        assert_eq!(sound_group_for_block_name("sand"), SAND_SOUNDS);
        assert_eq!(sound_group_for_block_name("gravel"), GRAVEL_SOUNDS);
        assert_eq!(sound_group_for_block_name("iron_block"), METAL_SOUNDS);
        assert_eq!(sound_group_for_block_name("stone"), STONE_SOUNDS);
    }
}
