//! Vanilla Minecraft `26.3` Brewing Stand recipe graph and bottle transformations.

use crate::ItemStack;
use sky_data::generated_items::id as item_id;

/// Returns `true` if `item_id` is accepted into Brewing Stand bottle slots (`0..3`).
#[inline]
pub const fn is_potion_bottle(id: u32) -> bool {
    matches!(
        id,
        item_id::POTION | item_id::SPLASH_POTION | item_id::LINGERING_POTION
    )
}

/// Returns `true` if `item_id` is accepted into the Brewing Stand fuel slot (`4`).
#[inline]
pub const fn is_brewing_fuel(id: u32) -> bool {
    id == item_id::BLAZE_POWDER
}

/// Returns `true` if `item_id` is a valid Brewing Stand top reagent ingredient (`slot 3`).
#[inline]
pub const fn is_brewing_reagent(id: u32) -> bool {
    matches!(
        id,
        item_id::NETHER_WART
            | item_id::SUGAR
            | item_id::SPIDER_EYE
            | item_id::FERMENTED_SPIDER_EYE
            | item_id::GLISTERING_MELON_SLICE
            | item_id::MAGMA_CREAM
            | item_id::GHAST_TEAR
            | item_id::BLAZE_POWDER
            | item_id::RABBIT_FOOT
            | item_id::PUFFERFISH
            | item_id::GOLDEN_CARROT
            | item_id::TURTLE_HELMET
            | item_id::PHANTOM_MEMBRANE
            | item_id::BREEZE_ROD
            | item_id::COBWEB
            | item_id::SLIME_BLOCK
            | item_id::STONE
            | item_id::REDSTONE
            | item_id::GLOWSTONE_DUST
            | item_id::GUNPOWDER
            | item_id::DRAGON_BREATH
    )
}

/// Resolves the brewed `ItemStack` output for one bottle slot + reagent, or `None` if no recipe matches.
pub fn brew_transform(bottle: ItemStack, reagent_item_id: u32) -> Option<ItemStack> {
    if bottle.is_empty() || !is_potion_bottle(bottle.item_id) {
        return None;
    }
    let pid = bottle.potion_id_opt().unwrap_or(0); // default water=0

    // 1. Container form conversions (`potion` -> `splash_potion` -> `lingering_potion`)
    if reagent_item_id == item_id::GUNPOWDER && bottle.item_id == item_id::POTION {
        return Some(ItemStack::with_potion(item_id::SPLASH_POTION, 1, pid));
    }
    if reagent_item_id == item_id::DRAGON_BREATH && bottle.item_id == item_id::SPLASH_POTION {
        return Some(ItemStack::with_potion(item_id::LINGERING_POTION, 1, pid));
    }

    // 2. Potion variant mix / extend / amplify / corrupt
    let next_pid = match (pid, reagent_item_id) {
        // Water -> Base
        (0, item_id::NETHER_WART) => 3, // awkward
        (
            0,
            item_id::SUGAR
            | item_id::SPIDER_EYE
            | item_id::GLISTERING_MELON_SLICE
            | item_id::MAGMA_CREAM
            | item_id::GHAST_TEAR
            | item_id::BLAZE_POWDER
            | item_id::RABBIT_FOOT,
        ) => 1, // mundane
        (0, item_id::GLOWSTONE_DUST) => 2, // thick
        (0, item_id::FERMENTED_SPIDER_EYE) => 37, // weakness

        // Awkward -> Primary potions
        (3, item_id::GOLDEN_CARROT) => 4,           // night_vision
        (3, item_id::RABBIT_FOOT) => 8,             // leaping
        (3, item_id::MAGMA_CREAM) => 11,            // fire_resistance
        (3, item_id::SUGAR) => 13,                  // swiftness
        (3, item_id::TURTLE_HELMET) => 19,          // turtle_master
        (3, item_id::PUFFERFISH) => 22,             // water_breathing
        (3, item_id::GLISTERING_MELON_SLICE) => 24, // healing
        (3, item_id::SPIDER_EYE) => 28,             // poison
        (3, item_id::GHAST_TEAR) => 31,             // regeneration
        (3, item_id::BLAZE_POWDER) => 34,           // strength
        (3, item_id::PHANTOM_MEMBRANE) => 40,       // slow_falling
        (3, item_id::BREEZE_ROD) => 42,             // wind_charged
        (3, item_id::COBWEB) => 43,                 // weaving
        (3, item_id::SLIME_BLOCK) => 44,            // oozing
        (3, item_id::STONE) => 45,                  // infested

        // Redstone duration extensions
        (4, item_id::REDSTONE) => 5,   // long_night_vision
        (6, item_id::REDSTONE) => 7,   // long_invisibility
        (8, item_id::REDSTONE) => 9,   // long_leaping
        (11, item_id::REDSTONE) => 12, // long_fire_resistance
        (13, item_id::REDSTONE) => 14, // long_swiftness
        (16, item_id::REDSTONE) => 17, // long_slowness
        (19, item_id::REDSTONE) => 20, // long_turtle_master
        (22, item_id::REDSTONE) => 23, // long_water_breathing
        (28, item_id::REDSTONE) => 29, // long_poison
        (31, item_id::REDSTONE) => 32, // long_regeneration
        (34, item_id::REDSTONE) => 35, // long_strength
        (37, item_id::REDSTONE) => 38, // long_weakness
        (40, item_id::REDSTONE) => 41, // long_slow_falling

        // Glowstone potency amplifiers
        (8, item_id::GLOWSTONE_DUST) => 10,  // strong_leaping
        (13, item_id::GLOWSTONE_DUST) => 15, // strong_swiftness
        (16, item_id::GLOWSTONE_DUST) => 18, // strong_slowness
        (19, item_id::GLOWSTONE_DUST) => 21, // strong_turtle_master
        (24, item_id::GLOWSTONE_DUST) => 25, // strong_healing
        (26, item_id::GLOWSTONE_DUST) => 27, // strong_harming
        (28, item_id::GLOWSTONE_DUST) => 30, // strong_poison
        (31, item_id::GLOWSTONE_DUST) => 33, // strong_regeneration
        (34, item_id::GLOWSTONE_DUST) => 36, // strong_strength

        // Fermented Spider Eye corruptions
        (4, item_id::FERMENTED_SPIDER_EYE) => 6, // night_vision -> invisibility
        (5, item_id::FERMENTED_SPIDER_EYE) => 7, // long_night_vision -> long_invisibility
        (8, item_id::FERMENTED_SPIDER_EYE) => 16, // leaping -> slowness
        (9, item_id::FERMENTED_SPIDER_EYE) => 17, // long_leaping -> long_slowness
        (13, item_id::FERMENTED_SPIDER_EYE) => 16, // swiftness -> slowness
        (14, item_id::FERMENTED_SPIDER_EYE) => 17, // long_swiftness -> long_slowness
        (24, item_id::FERMENTED_SPIDER_EYE) => 26, // healing -> harming
        (25, item_id::FERMENTED_SPIDER_EYE) => 27, // strong_healing -> strong_harming
        (28, item_id::FERMENTED_SPIDER_EYE) => 26, // poison -> harming
        (30, item_id::FERMENTED_SPIDER_EYE) => 27, // strong_poison -> strong_harming

        _ => return None,
    };

    Some(ItemStack::with_potion(bottle.item_id, 1, next_pid))
}
