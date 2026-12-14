//! Server-side status potion effects (all 40 MC `26.3` `Registries.MOB_EFFECT` entries) and
//! `46` `Registries.POTION` definitions for Solara-Sky.

use sky_data::generated_effects::id as effect_id;

/// All `46` MC `26.3` `minecraft:potion` registry IDs (`registries.json`).
pub mod potion_id {
    pub const WATER: u8 = 0;
    pub const MUNDANE: u8 = 1;
    pub const THICK: u8 = 2;
    pub const AWKWARD: u8 = 3;
    pub const NIGHT_VISION: u8 = 4;
    pub const LONG_NIGHT_VISION: u8 = 5;
    pub const INVISIBILITY: u8 = 6;
    pub const LONG_INVISIBILITY: u8 = 7;
    pub const LEAPING: u8 = 8;
    pub const LONG_LEAPING: u8 = 9;
    pub const STRONG_LEAPING: u8 = 10;
    pub const FIRE_RESISTANCE: u8 = 11;
    pub const LONG_FIRE_RESISTANCE: u8 = 12;
    pub const SWIFTNESS: u8 = 13;
    pub const LONG_SWIFTNESS: u8 = 14;
    pub const STRONG_SWIFTNESS: u8 = 15;
    pub const SLOWNESS: u8 = 16;
    pub const LONG_SLOWNESS: u8 = 17;
    pub const STRONG_SLOWNESS: u8 = 18;
    pub const TURTLE_MASTER: u8 = 19;
    pub const LONG_TURTLE_MASTER: u8 = 20;
    pub const STRONG_TURTLE_MASTER: u8 = 21;
    pub const WATER_BREATHING: u8 = 22;
    pub const LONG_WATER_BREATHING: u8 = 23;
    pub const HEALING: u8 = 24;
    pub const STRONG_HEALING: u8 = 25;
    pub const HARMING: u8 = 26;
    pub const STRONG_HARMING: u8 = 27;
    pub const POISON: u8 = 28;
    pub const LONG_POISON: u8 = 29;
    pub const STRONG_POISON: u8 = 30;
    pub const REGENERATION: u8 = 31;
    pub const LONG_REGENERATION: u8 = 32;
    pub const STRONG_REGENERATION: u8 = 33;
    pub const STRENGTH: u8 = 34;
    pub const LONG_STRENGTH: u8 = 35;
    pub const STRONG_STRENGTH: u8 = 36;
    pub const WEAKNESS: u8 = 37;
    pub const LONG_WEAKNESS: u8 = 38;
    pub const LUCK: u8 = 39;
    pub const SLOW_FALLING: u8 = 40;
    pub const LONG_SLOW_FALLING: u8 = 41;
    pub const WIND_CHARGED: u8 = 42;
    pub const WEAVING: u8 = 43;
    pub const OOZING: u8 = 44;
    pub const INFESTED: u8 = 45;
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PotionEffectSpec {
    pub effect_id: u32,
    pub amplifier: u8,
    pub duration_ticks: i32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ActiveEffect {
    pub effect_id: u32,
    pub amplifier: u8,
    pub duration_ticks: i32,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct EffectTickOutcome {
    pub heal_hp: f32,
    pub poison_damage: f32,
    pub wither_damage: f32,
    pub food_points: i32,
    pub saturation_bonus: f32,
    pub exhaustion_penalty: f32,
    pub expired: Vec<u32>,
}

#[derive(Debug, Clone, Default)]
pub struct PlayerEffects {
    active: Vec<ActiveEffect>,
}

/// Resolves any of all `40` MC `26.3` `minecraft:mob_effect` names (`speed` .. `breath_of_the_nautilus`).
pub fn effect_id_from_name(name: &str) -> Option<u32> {
    match name
        .trim()
        .trim_start_matches("minecraft:")
        .to_ascii_lowercase()
        .as_str()
    {
        "speed" => Some(effect_id::SPEED),
        "slowness" => Some(effect_id::SLOWNESS),
        "haste" => Some(effect_id::HASTE),
        "mining_fatigue" => Some(effect_id::MINING_FATIGUE),
        "strength" => Some(effect_id::STRENGTH),
        "instant_health" | "healing" => Some(effect_id::INSTANT_HEALTH),
        "instant_damage" | "harming" => Some(effect_id::INSTANT_DAMAGE),
        "jump_boost" => Some(effect_id::JUMP_BOOST),
        "nausea" => Some(effect_id::NAUSEA),
        "regeneration" | "regen" => Some(effect_id::REGENERATION),
        "resistance" => Some(effect_id::RESISTANCE),
        "fire_resistance" => Some(effect_id::FIRE_RESISTANCE),
        "water_breathing" => Some(effect_id::WATER_BREATHING),
        "invisibility" => Some(effect_id::INVISIBILITY),
        "blindness" => Some(effect_id::BLINDNESS),
        "night_vision" => Some(effect_id::NIGHT_VISION),
        "hunger" => Some(effect_id::HUNGER),
        "weakness" => Some(effect_id::WEAKNESS),
        "poison" => Some(effect_id::POISON),
        "wither" => Some(effect_id::WITHER),
        "health_boost" => Some(effect_id::HEALTH_BOOST),
        "absorption" => Some(effect_id::ABSORPTION),
        "saturation" => Some(effect_id::SATURATION),
        "glowing" => Some(effect_id::GLOWING),
        "levitation" => Some(effect_id::LEVITATION),
        "luck" => Some(effect_id::LUCK),
        "unluck" | "bad_luck" => Some(effect_id::UNLUCK),
        "slow_falling" => Some(effect_id::SLOW_FALLING),
        "conduit_power" => Some(effect_id::CONDUIT_POWER),
        "dolphins_grace" => Some(effect_id::DOLPHINS_GRACE),
        "bad_omen" => Some(effect_id::BAD_OMEN),
        "hero_of_the_village" => Some(effect_id::HERO_OF_THE_VILLAGE),
        "darkness" => Some(effect_id::DARKNESS),
        "trial_omen" => Some(effect_id::TRIAL_OMEN),
        "raid_omen" => Some(effect_id::RAID_OMEN),
        "wind_charged" => Some(effect_id::WIND_CHARGED),
        "weaving" => Some(effect_id::WEAVING),
        "oozing" => Some(effect_id::OOZING),
        "infested" => Some(effect_id::INFESTED),
        "breath_of_the_nautilus" => Some(effect_id::BREATH_OF_THE_NAUTILUS),
        _ => None,
    }
}

/// Canonical MC `26.3` key name for any `0..=39` mob effect ID.
pub const fn effect_name(id: u32) -> &'static str {
    match id {
        0 => "speed",
        1 => "slowness",
        2 => "haste",
        3 => "mining_fatigue",
        4 => "strength",
        5 => "instant_health",
        6 => "instant_damage",
        7 => "jump_boost",
        8 => "nausea",
        9 => "regeneration",
        10 => "resistance",
        11 => "fire_resistance",
        12 => "water_breathing",
        13 => "invisibility",
        14 => "blindness",
        15 => "night_vision",
        16 => "hunger",
        17 => "weakness",
        18 => "poison",
        19 => "wither",
        20 => "health_boost",
        21 => "absorption",
        22 => "saturation",
        23 => "glowing",
        24 => "levitation",
        25 => "luck",
        26 => "unluck",
        27 => "slow_falling",
        28 => "conduit_power",
        29 => "dolphins_grace",
        30 => "bad_omen",
        31 => "hero_of_the_village",
        32 => "darkness",
        33 => "trial_omen",
        34 => "raid_omen",
        35 => "wind_charged",
        36 => "weaving",
        37 => "oozing",
        38 => "infested",
        39 => "breath_of_the_nautilus",
        _ => "unknown",
    }
}

/// Returns `true` if the effect triggers immediately (no timed bar / icon persistence).
pub const fn is_instantaneous(id: u32) -> bool {
    matches!(
        id,
        effect_id::INSTANT_HEALTH | effect_id::INSTANT_DAMAGE | effect_id::SATURATION
    )
}

/// Canonical ARGB particle / bottle tint color for a mob effect (`0xAA_RR_GG_BB` with alpha `0xFF`).
pub const fn effect_color(id: u32) -> i32 {
    let rgb: u32 = match id {
        0 => 0x33EBFF,  // speed
        1 => 0x8BAFE0,  // slowness
        2 => 0xD9C043,  // haste
        3 => 0x4A4217,  // mining_fatigue
        4 => 0xFFC700,  // strength
        5 => 0xF82423,  // instant_health
        6 => 0xA9656A,  // instant_damage
        7 => 0xFDFF84,  // jump_boost
        8 => 0x551D4A,  // nausea
        9 => 0xCD5CAB,  // regeneration
        10 => 0x9146F0, // resistance
        11 => 0xFF9900, // fire_resistance
        12 => 0x98DAC0, // water_breathing
        13 => 0xF6F6F6, // invisibility
        14 => 0x1F1F23, // blindness
        15 => 0xC2FF66, // night_vision
        16 => 0x587653, // hunger
        17 => 0x484D48, // weakness
        18 => 0x87A363, // poison
        19 => 0x736156, // wither
        20 => 0xF87D23, // health_boost
        21 => 0x2552A5, // absorption
        22 => 0xF82423, // saturation
        23 => 0x94A061, // glowing
        24 => 0xCEFFFF, // levitation
        25 => 0x59C106, // luck
        26 => 0xC0A44D, // unluck
        27 => 0xF3CFB9, // slow_falling
        28 => 0x1DC2D1, // conduit_power
        29 => 0x88A3BE, // dolphins_grace
        30 => 0x0B6138, // bad_omen
        31 => 0x44FF44, // hero_of_the_village
        32 => 0x292721, // darkness
        33 => 0x16A6A6, // trial_omen
        34 => 0xDE4058, // raid_omen
        35 => 0xBDC9FF, // wind_charged
        36 => 0x78695A, // weaving
        37 => 0x99FFA3, // oozing
        38 => 0x8C9B8C, // infested
        39 => 0x21909B, // breath_of_the_nautilus
        _ => 0x385DC6,
    };
    (0xFF00_0000u32 | rgb) as i32
}

/// Resolves a MC `26.3` `minecraft:potion` name (`0..=45`) to its registry ID.
pub fn potion_id_from_name(name: &str) -> Option<u8> {
    match name
        .trim()
        .trim_start_matches("minecraft:")
        .to_ascii_lowercase()
        .as_str()
    {
        "water" => Some(potion_id::WATER),
        "mundane" => Some(potion_id::MUNDANE),
        "thick" => Some(potion_id::THICK),
        "awkward" => Some(potion_id::AWKWARD),
        "night_vision" => Some(potion_id::NIGHT_VISION),
        "long_night_vision" => Some(potion_id::LONG_NIGHT_VISION),
        "invisibility" => Some(potion_id::INVISIBILITY),
        "long_invisibility" => Some(potion_id::LONG_INVISIBILITY),
        "leaping" | "jump_boost" => Some(potion_id::LEAPING),
        "long_leaping" => Some(potion_id::LONG_LEAPING),
        "strong_leaping" => Some(potion_id::STRONG_LEAPING),
        "fire_resistance" => Some(potion_id::FIRE_RESISTANCE),
        "long_fire_resistance" => Some(potion_id::LONG_FIRE_RESISTANCE),
        "swiftness" | "speed" => Some(potion_id::SWIFTNESS),
        "long_swiftness" => Some(potion_id::LONG_SWIFTNESS),
        "strong_swiftness" => Some(potion_id::STRONG_SWIFTNESS),
        "slowness" => Some(potion_id::SLOWNESS),
        "long_slowness" => Some(potion_id::LONG_SLOWNESS),
        "strong_slowness" => Some(potion_id::STRONG_SLOWNESS),
        "turtle_master" => Some(potion_id::TURTLE_MASTER),
        "long_turtle_master" => Some(potion_id::LONG_TURTLE_MASTER),
        "strong_turtle_master" => Some(potion_id::STRONG_TURTLE_MASTER),
        "water_breathing" => Some(potion_id::WATER_BREATHING),
        "long_water_breathing" => Some(potion_id::LONG_WATER_BREATHING),
        "healing" | "instant_health" => Some(potion_id::HEALING),
        "strong_healing" => Some(potion_id::STRONG_HEALING),
        "harming" | "instant_damage" => Some(potion_id::HARMING),
        "strong_harming" => Some(potion_id::STRONG_HARMING),
        "poison" => Some(potion_id::POISON),
        "long_poison" => Some(potion_id::LONG_POISON),
        "strong_poison" => Some(potion_id::STRONG_POISON),
        "regeneration" => Some(potion_id::REGENERATION),
        "long_regeneration" => Some(potion_id::LONG_REGENERATION),
        "strong_regeneration" => Some(potion_id::STRONG_REGENERATION),
        "strength" => Some(potion_id::STRENGTH),
        "long_strength" => Some(potion_id::LONG_STRENGTH),
        "strong_strength" => Some(potion_id::STRONG_STRENGTH),
        "weakness" => Some(potion_id::WEAKNESS),
        "long_weakness" => Some(potion_id::LONG_WEAKNESS),
        "luck" => Some(potion_id::LUCK),
        "slow_falling" => Some(potion_id::SLOW_FALLING),
        "long_slow_falling" => Some(potion_id::LONG_SLOW_FALLING),
        "wind_charged" => Some(potion_id::WIND_CHARGED),
        "weaving" => Some(potion_id::WEAVING),
        "oozing" => Some(potion_id::OOZING),
        "infested" => Some(potion_id::INFESTED),
        _ => None,
    }
}

pub const fn potion_name(id: u8) -> &'static str {
    match id {
        0 => "water",
        1 => "mundane",
        2 => "thick",
        3 => "awkward",
        4 => "night_vision",
        5 => "long_night_vision",
        6 => "invisibility",
        7 => "long_invisibility",
        8 => "leaping",
        9 => "long_leaping",
        10 => "strong_leaping",
        11 => "fire_resistance",
        12 => "long_fire_resistance",
        13 => "swiftness",
        14 => "long_swiftness",
        15 => "strong_swiftness",
        16 => "slowness",
        17 => "long_slowness",
        18 => "strong_slowness",
        19 => "turtle_master",
        20 => "long_turtle_master",
        21 => "strong_turtle_master",
        22 => "water_breathing",
        23 => "long_water_breathing",
        24 => "healing",
        25 => "strong_healing",
        26 => "harming",
        27 => "strong_harming",
        28 => "poison",
        29 => "long_poison",
        30 => "strong_poison",
        31 => "regeneration",
        32 => "long_regeneration",
        33 => "strong_regeneration",
        34 => "strength",
        35 => "long_strength",
        36 => "strong_strength",
        37 => "weakness",
        38 => "long_weakness",
        39 => "luck",
        40 => "slow_falling",
        41 => "long_slow_falling",
        42 => "wind_charged",
        43 => "weaving",
        44 => "oozing",
        45 => "infested",
        _ => "water",
    }
}

/// Returns Vanilla effect list (`(effect_id, amplifier, duration_ticks)`) for any potion `0..=45`.
pub const fn potion_effects(id: u8) -> &'static [PotionEffectSpec] {
    const NV: &[PotionEffectSpec] = &[PotionEffectSpec {
        effect_id: effect_id::NIGHT_VISION,
        amplifier: 0,
        duration_ticks: 3600,
    }];
    const L_NV: &[PotionEffectSpec] = &[PotionEffectSpec {
        effect_id: effect_id::NIGHT_VISION,
        amplifier: 0,
        duration_ticks: 9600,
    }];
    const INV: &[PotionEffectSpec] = &[PotionEffectSpec {
        effect_id: effect_id::INVISIBILITY,
        amplifier: 0,
        duration_ticks: 3600,
    }];
    const L_INV: &[PotionEffectSpec] = &[PotionEffectSpec {
        effect_id: effect_id::INVISIBILITY,
        amplifier: 0,
        duration_ticks: 9600,
    }];
    const LEAP: &[PotionEffectSpec] = &[PotionEffectSpec {
        effect_id: effect_id::JUMP_BOOST,
        amplifier: 0,
        duration_ticks: 3600,
    }];
    const L_LEAP: &[PotionEffectSpec] = &[PotionEffectSpec {
        effect_id: effect_id::JUMP_BOOST,
        amplifier: 0,
        duration_ticks: 9600,
    }];
    const S_LEAP: &[PotionEffectSpec] = &[PotionEffectSpec {
        effect_id: effect_id::JUMP_BOOST,
        amplifier: 1,
        duration_ticks: 1800,
    }];
    const FRES: &[PotionEffectSpec] = &[PotionEffectSpec {
        effect_id: effect_id::FIRE_RESISTANCE,
        amplifier: 0,
        duration_ticks: 3600,
    }];
    const L_FRES: &[PotionEffectSpec] = &[PotionEffectSpec {
        effect_id: effect_id::FIRE_RESISTANCE,
        amplifier: 0,
        duration_ticks: 9600,
    }];
    const SWF: &[PotionEffectSpec] = &[PotionEffectSpec {
        effect_id: effect_id::SPEED,
        amplifier: 0,
        duration_ticks: 3600,
    }];
    const L_SWF: &[PotionEffectSpec] = &[PotionEffectSpec {
        effect_id: effect_id::SPEED,
        amplifier: 0,
        duration_ticks: 9600,
    }];
    const S_SWF: &[PotionEffectSpec] = &[PotionEffectSpec {
        effect_id: effect_id::SPEED,
        amplifier: 1,
        duration_ticks: 1800,
    }];
    const SLW: &[PotionEffectSpec] = &[PotionEffectSpec {
        effect_id: effect_id::SLOWNESS,
        amplifier: 0,
        duration_ticks: 1800,
    }];
    const L_SLW: &[PotionEffectSpec] = &[PotionEffectSpec {
        effect_id: effect_id::SLOWNESS,
        amplifier: 0,
        duration_ticks: 4800,
    }];
    const S_SLW: &[PotionEffectSpec] = &[PotionEffectSpec {
        effect_id: effect_id::SLOWNESS,
        amplifier: 3,
        duration_ticks: 400,
    }];
    const TM: &[PotionEffectSpec] = &[
        PotionEffectSpec {
            effect_id: effect_id::SLOWNESS,
            amplifier: 3,
            duration_ticks: 400,
        },
        PotionEffectSpec {
            effect_id: effect_id::RESISTANCE,
            amplifier: 2,
            duration_ticks: 400,
        },
    ];
    const L_TM: &[PotionEffectSpec] = &[
        PotionEffectSpec {
            effect_id: effect_id::SLOWNESS,
            amplifier: 3,
            duration_ticks: 800,
        },
        PotionEffectSpec {
            effect_id: effect_id::RESISTANCE,
            amplifier: 2,
            duration_ticks: 800,
        },
    ];
    const S_TM: &[PotionEffectSpec] = &[
        PotionEffectSpec {
            effect_id: effect_id::SLOWNESS,
            amplifier: 5,
            duration_ticks: 400,
        },
        PotionEffectSpec {
            effect_id: effect_id::RESISTANCE,
            amplifier: 3,
            duration_ticks: 400,
        },
    ];
    const WB: &[PotionEffectSpec] = &[PotionEffectSpec {
        effect_id: effect_id::WATER_BREATHING,
        amplifier: 0,
        duration_ticks: 3600,
    }];
    const L_WB: &[PotionEffectSpec] = &[PotionEffectSpec {
        effect_id: effect_id::WATER_BREATHING,
        amplifier: 0,
        duration_ticks: 9600,
    }];
    const HEAL: &[PotionEffectSpec] = &[PotionEffectSpec {
        effect_id: effect_id::INSTANT_HEALTH,
        amplifier: 0,
        duration_ticks: 1,
    }];
    const S_HEAL: &[PotionEffectSpec] = &[PotionEffectSpec {
        effect_id: effect_id::INSTANT_HEALTH,
        amplifier: 1,
        duration_ticks: 1,
    }];
    const HARM: &[PotionEffectSpec] = &[PotionEffectSpec {
        effect_id: effect_id::INSTANT_DAMAGE,
        amplifier: 0,
        duration_ticks: 1,
    }];
    const S_HARM: &[PotionEffectSpec] = &[PotionEffectSpec {
        effect_id: effect_id::INSTANT_DAMAGE,
        amplifier: 1,
        duration_ticks: 1,
    }];
    const POI: &[PotionEffectSpec] = &[PotionEffectSpec {
        effect_id: effect_id::POISON,
        amplifier: 0,
        duration_ticks: 900,
    }];
    const L_POI: &[PotionEffectSpec] = &[PotionEffectSpec {
        effect_id: effect_id::POISON,
        amplifier: 0,
        duration_ticks: 1800,
    }];
    const S_POI: &[PotionEffectSpec] = &[PotionEffectSpec {
        effect_id: effect_id::POISON,
        amplifier: 1,
        duration_ticks: 432,
    }];
    const REG: &[PotionEffectSpec] = &[PotionEffectSpec {
        effect_id: effect_id::REGENERATION,
        amplifier: 0,
        duration_ticks: 900,
    }];
    const L_REG: &[PotionEffectSpec] = &[PotionEffectSpec {
        effect_id: effect_id::REGENERATION,
        amplifier: 0,
        duration_ticks: 1800,
    }];
    const S_REG: &[PotionEffectSpec] = &[PotionEffectSpec {
        effect_id: effect_id::REGENERATION,
        amplifier: 1,
        duration_ticks: 450,
    }];
    const STR: &[PotionEffectSpec] = &[PotionEffectSpec {
        effect_id: effect_id::STRENGTH,
        amplifier: 0,
        duration_ticks: 3600,
    }];
    const L_STR: &[PotionEffectSpec] = &[PotionEffectSpec {
        effect_id: effect_id::STRENGTH,
        amplifier: 0,
        duration_ticks: 9600,
    }];
    const S_STR: &[PotionEffectSpec] = &[PotionEffectSpec {
        effect_id: effect_id::STRENGTH,
        amplifier: 1,
        duration_ticks: 1800,
    }];
    const WK: &[PotionEffectSpec] = &[PotionEffectSpec {
        effect_id: effect_id::WEAKNESS,
        amplifier: 0,
        duration_ticks: 1800,
    }];
    const L_WK: &[PotionEffectSpec] = &[PotionEffectSpec {
        effect_id: effect_id::WEAKNESS,
        amplifier: 0,
        duration_ticks: 4800,
    }];
    const LCK: &[PotionEffectSpec] = &[PotionEffectSpec {
        effect_id: effect_id::LUCK,
        amplifier: 0,
        duration_ticks: 6000,
    }];
    const SF: &[PotionEffectSpec] = &[PotionEffectSpec {
        effect_id: effect_id::SLOW_FALLING,
        amplifier: 0,
        duration_ticks: 1800,
    }];
    const L_SF: &[PotionEffectSpec] = &[PotionEffectSpec {
        effect_id: effect_id::SLOW_FALLING,
        amplifier: 0,
        duration_ticks: 4800,
    }];
    const WC: &[PotionEffectSpec] = &[PotionEffectSpec {
        effect_id: effect_id::WIND_CHARGED,
        amplifier: 0,
        duration_ticks: 3600,
    }];
    const WV: &[PotionEffectSpec] = &[PotionEffectSpec {
        effect_id: effect_id::WEAVING,
        amplifier: 0,
        duration_ticks: 3600,
    }];
    const OZ: &[PotionEffectSpec] = &[PotionEffectSpec {
        effect_id: effect_id::OOZING,
        amplifier: 0,
        duration_ticks: 3600,
    }];
    const INF: &[PotionEffectSpec] = &[PotionEffectSpec {
        effect_id: effect_id::INFESTED,
        amplifier: 0,
        duration_ticks: 3600,
    }];

    match id {
        4 => NV,
        5 => L_NV,
        6 => INV,
        7 => L_INV,
        8 => LEAP,
        9 => L_LEAP,
        10 => S_LEAP,
        11 => FRES,
        12 => L_FRES,
        13 => SWF,
        14 => L_SWF,
        15 => S_SWF,
        16 => SLW,
        17 => L_SLW,
        18 => S_SLW,
        19 => TM,
        20 => L_TM,
        21 => S_TM,
        22 => WB,
        23 => L_WB,
        24 => HEAL,
        25 => S_HEAL,
        26 => HARM,
        27 => S_HARM,
        28 => POI,
        29 => L_POI,
        30 => S_POI,
        31 => REG,
        32 => L_REG,
        33 => S_REG,
        34 => STR,
        35 => L_STR,
        36 => S_STR,
        37 => WK,
        38 => L_WK,
        39 => LCK,
        40 => SF,
        41 => L_SF,
        42 => WC,
        43 => WV,
        44 => OZ,
        45 => INF,
        _ => &[],
    }
}

/// Computes Vanilla `PotionContents` ARGB color for a `minecraft:potion` ID.
pub const fn potion_color(id: u8) -> i32 {
    let effects = potion_effects(id);
    if effects.is_empty() {
        0xFF38_5DC6u32 as i32 // Vanilla BASE_POTION_COLOR (-13083194)
    } else {
        effect_color(effects[0].effect_id)
    }
}

impl PlayerEffects {
    pub const fn new() -> Self {
        Self { active: Vec::new() }
    }

    pub fn active_slice(&self) -> &[ActiveEffect] {
        &self.active
    }

    pub fn apply(&mut self, effect_id: u32, amplifier: u8, duration_ticks: i32) {
        if duration_ticks <= 0 || is_instantaneous(effect_id) {
            return;
        }
        if let Some(existing) = self.active.iter_mut().find(|e| e.effect_id == effect_id) {
            existing.amplifier = existing.amplifier.max(amplifier);
            existing.duration_ticks = existing.duration_ticks.max(duration_ticks);
        } else {
            self.active.push(ActiveEffect {
                effect_id,
                amplifier,
                duration_ticks,
            });
        }
    }

    pub fn clear(&mut self) -> Vec<u32> {
        self.active.drain(..).map(|e| e.effect_id).collect()
    }

    pub fn has_effect(&self, id: u32) -> bool {
        self.active.iter().any(|e| e.effect_id == id)
    }

    pub fn amplifier_of(&self, id: u32) -> Option<u8> {
        self.active
            .iter()
            .find(|e| e.effect_id == id)
            .map(|e| e.amplifier)
    }

    /// Net melee damage modifier (`Strength` `+3.0*(lvl+1)`, `Weakness` `-4.0*(lvl+1)`).
    pub fn melee_damage_bonus(&self) -> f32 {
        let pos = self
            .amplifier_of(effect_id::STRENGTH)
            .map_or(0.0, |a| 3.0 * f32::from(a + 1));
        let neg = self
            .amplifier_of(effect_id::WEAKNESS)
            .map_or(0.0, |a| 4.0 * f32::from(a + 1));
        pos - neg
    }

    /// Mining speed multiplier (`Haste`/`Conduit Power` `+20%` per tier, `Mining Fatigue` `0.3^(tier+1)`).
    pub fn mining_speed_multiplier(&self, in_water: bool) -> f32 {
        let mut mul = 1.0f32;
        if let Some(a) = self.amplifier_of(effect_id::HASTE) {
            mul *= 1.0 + 0.20 * f32::from(a + 1);
        } else if in_water && let Some(a) = self.amplifier_of(effect_id::CONDUIT_POWER) {
            mul *= 1.0 + 0.20 * f32::from(a + 1);
        }
        if let Some(f) = self.amplifier_of(effect_id::MINING_FATIGUE) {
            mul *= match f {
                0 => 0.30,
                1 => 0.09,
                2 => 0.0027,
                _ => 0.00081,
            };
        }
        mul
    }

    /// Incoming damage multiplier from `Resistance` (`0.80` for tier I, `0.60` for tier II, etc.).
    pub fn damage_resistance_multiplier(&self) -> f32 {
        self.amplifier_of(effect_id::RESISTANCE)
            .map_or(1.0, |a| (1.0 - 0.20 * f32::from(a + 1)).max(0.20))
    }

    pub fn has_fire_resistance(&self) -> bool {
        self.has_effect(effect_id::FIRE_RESISTANCE)
    }

    pub fn has_water_breathing(&self) -> bool {
        self.has_effect(effect_id::WATER_BREATHING)
            || self.has_effect(effect_id::CONDUIT_POWER)
            || self.has_effect(effect_id::BREATH_OF_THE_NAUTILUS)
    }

    pub fn has_slow_falling(&self) -> bool {
        self.has_effect(effect_id::SLOW_FALLING)
    }

    pub fn has_invisibility(&self) -> bool {
        self.has_effect(effect_id::INVISIBILITY)
    }

    pub fn has_glowing(&self) -> bool {
        self.has_effect(effect_id::GLOWING)
    }

    pub fn fall_distance_reduction(&self) -> f32 {
        self.amplifier_of(effect_id::JUMP_BOOST)
            .map_or(0.0, |a| f32::from(a + 1))
    }

    pub fn health_boost_bonus(&self) -> f32 {
        self.amplifier_of(effect_id::HEALTH_BOOST)
            .map_or(0.0, |a| 4.0 * f32::from(a + 1))
    }

    /// Back-compatible simple tick returning `(regen_hp, expired_effect_ids)`.
    pub fn tick(&mut self, tick_number: u64) -> (f32, Vec<u32>) {
        let out = self.tick_detailed(tick_number);
        (out.heal_hp, out.expired)
    }

    /// Steps all active effect timers by `1` tick (`50 ms`), handling `Regeneration`,
    /// `Poison`, `Wither`, `Hunger`, and expirations.
    pub fn tick_detailed(&mut self, tick_number: u64) -> EffectTickOutcome {
        let mut out = EffectTickOutcome::default();
        if let Some(reg) = self
            .active
            .iter()
            .find(|e| e.effect_id == effect_id::REGENERATION)
        {
            let period = (50u64 >> reg.amplifier.min(4)).max(1);
            if tick_number.is_multiple_of(period) {
                out.heal_hp += 1.0;
            }
        }
        if let Some(poi) = self
            .active
            .iter()
            .find(|e| e.effect_id == effect_id::POISON)
        {
            let period = (25u64 >> poi.amplifier.min(4)).max(1);
            if tick_number.is_multiple_of(period) {
                out.poison_damage += 1.0;
            }
        }
        if let Some(wit) = self
            .active
            .iter()
            .find(|e| e.effect_id == effect_id::WITHER)
        {
            let period = (40u64 >> wit.amplifier.min(4)).max(1);
            if tick_number.is_multiple_of(period) {
                out.wither_damage += 1.0;
            }
        }
        if let Some(hun) = self
            .active
            .iter()
            .find(|e| e.effect_id == effect_id::HUNGER)
        {
            out.exhaustion_penalty += 0.005 * f32::from(hun.amplifier + 1);
        }

        let mut i = 0;
        while i < self.active.len() {
            self.active[i].duration_ticks -= 1;
            if self.active[i].duration_ticks <= 0 {
                out.expired.push(self.active.swap_remove(i).effect_id);
            } else {
                i += 1;
            }
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn strength_regeneration_and_expiration_work_accurately() {
        let mut fx = PlayerEffects::new();
        fx.apply(effect_id::STRENGTH, 0, 2);
        fx.apply(effect_id::REGENERATION, 1, 26);
        assert!((fx.melee_damage_bonus() - 3.0).abs() < 1e-5);

        let (h1, exp1) = fx.tick(24);
        assert_eq!(h1, 0.0);
        assert!(exp1.is_empty());

        let (h2, exp2) = fx.tick(25);
        assert_eq!(h2, 1.0);
        assert_eq!(exp2, vec![effect_id::STRENGTH]);
    }

    #[test]
    fn all_40_effects_and_46_potions_resolve_cleanly() {
        for id in 0..40u32 {
            let name = effect_name(id);
            assert_eq!(effect_id_from_name(name), Some(id));
        }
        for pid in 0..46u8 {
            let pname = potion_name(pid);
            assert_eq!(potion_id_from_name(pname), Some(pid));
        }
        assert_eq!(
            potion_effects(potion_id::SWIFTNESS)[0].effect_id,
            effect_id::SPEED
        );
        assert_eq!(
            potion_effects(potion_id::TURTLE_MASTER).len(),
            2,
            "Turtle Master grants Slowness IV + Resistance III"
        );
    }
}
