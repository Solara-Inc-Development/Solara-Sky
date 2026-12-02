use sky_data::generated_items;
use sky_data::generated_items::id as item_id;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ToolCategory {
    None,
    Pickaxe,
    Axe,
    Shovel,
    Hoe,
    Sword,
    Shears,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum ToolTier {
    None = 0,
    WoodOrGold = 1,
    Stone = 2,
    Iron = 3,
    Diamond = 4,
    Netherite = 5,
}

/// Compact 8-byte item stack representation (`item_id = 0` or `count = 0` represents empty).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct ItemStack {
    pub item_id: u32,
    pub count: u8,
    pub damage: u16,
}

impl ItemStack {
    pub const EMPTY: Self = Self {
        item_id: 0,
        count: 0,
        damage: 0,
    };

    pub const fn new(item_id: u32, count: u8) -> Self {
        Self::with_damage(item_id, count, 0)
    }

    pub const fn with_damage(item_id: u32, count: u8, damage: u16) -> Self {
        if item_id == 0 || count == 0 {
            Self::EMPTY
        } else {
            Self {
                item_id,
                count,
                damage,
            }
        }
    }

    pub fn from_key(key: &str, count: u8) -> Option<Self> {
        let def = generated_items::by_key(key)?;
        Some(Self::new(def.id, count))
    }

    #[inline]
    pub const fn is_empty(&self) -> bool {
        self.item_id == 0 || self.count == 0
    }

    pub fn key(&self) -> Option<&'static str> {
        if self.is_empty() {
            None
        } else {
            generated_items::by_id(self.item_id).map(|d| d.key)
        }
    }

    pub fn max_stack_size(&self) -> u8 {
        if self.is_empty() {
            return 64;
        }
        if self.max_durability().is_some() {
            return 1;
        }
        match generated_items::by_id(self.item_id).map(|d| d.key) {
            Some("minecraft:ender_pearl" | "minecraft:snowball" | "minecraft:egg") => 16,
            _ => 64,
        }
    }

    /// Official Vanilla MC `26.3` `minecraft:max_damage` durability cap for tools, weapons & armor.
    pub fn max_durability(&self) -> Option<u16> {
        if self.is_empty() {
            return None;
        }
        let k = generated_items::by_id(self.item_id)?.key;
        let short = k.strip_prefix("minecraft:").unwrap_or(k);
        if short.ends_with("_pickaxe")
            || short.ends_with("_axe")
            || short.ends_with("_shovel")
            || short.ends_with("_hoe")
            || short.ends_with("_sword")
        {
            if short.starts_with("wooden_") {
                return Some(59);
            } else if short.starts_with("golden_") {
                return Some(32);
            } else if short.starts_with("stone_") {
                return Some(131);
            } else if short.starts_with("iron_") {
                return Some(250);
            } else if short.starts_with("diamond_") {
                return Some(1561);
            } else if short.starts_with("netherite_") {
                return Some(2031);
            }
        }
        match short {
            "shears" => Some(238),
            "flint_and_steel" | "fishing_rod" => Some(64),
            "bow" => Some(384),
            "shield" => Some(336),
            "crossbow" => Some(465),
            "trident" => Some(250),
            "mace" => Some(500),
            "leather_helmet" => Some(55),
            "leather_chestplate" => Some(80),
            "leather_leggings" => Some(75),
            "leather_boots" => Some(65),
            "golden_helmet" => Some(77),
            "golden_chestplate" => Some(112),
            "golden_leggings" => Some(105),
            "golden_boots" => Some(91),
            "chainmail_helmet" | "iron_helmet" => Some(165),
            "chainmail_chestplate" | "iron_chestplate" => Some(240),
            "chainmail_leggings" | "iron_leggings" => Some(225),
            "chainmail_boots" | "iron_boots" => Some(195),
            "diamond_helmet" => Some(363),
            "diamond_chestplate" => Some(528),
            "diamond_leggings" => Some(495),
            "diamond_boots" => Some(429),
            "netherite_helmet" => Some(407),
            "netherite_chestplate" => Some(592),
            "netherite_leggings" => Some(555),
            "netherite_boots" => Some(481),
            _ => None,
        }
    }

    /// Resolves `(ToolCategory, ToolTier)` for Survival block harvest gating and mining speed.
    pub fn tool_category_and_tier(&self) -> (ToolCategory, ToolTier) {
        let Some(k) = self.key() else {
            return (ToolCategory::None, ToolTier::None);
        };
        let short = k.strip_prefix("minecraft:").unwrap_or(k);
        if short == "shears" {
            return (ToolCategory::Shears, ToolTier::Iron);
        }
        let cat = if short.ends_with("_pickaxe") {
            ToolCategory::Pickaxe
        } else if short.ends_with("_axe") {
            ToolCategory::Axe
        } else if short.ends_with("_shovel") {
            ToolCategory::Shovel
        } else if short.ends_with("_hoe") {
            ToolCategory::Hoe
        } else if short.ends_with("_sword") {
            ToolCategory::Sword
        } else {
            return (ToolCategory::None, ToolTier::None);
        };
        let tier = if short.starts_with("wooden_") || short.starts_with("golden_") {
            ToolTier::WoodOrGold
        } else if short.starts_with("stone_") {
            ToolTier::Stone
        } else if short.starts_with("iron_") {
            ToolTier::Iron
        } else if short.starts_with("diamond_") {
            ToolTier::Diamond
        } else if short.starts_with("netherite_") {
            ToolTier::Netherite
        } else {
            ToolTier::None
        };
        (cat, tier)
    }

    /// Vanilla tool speed multiplier when mining a matching block category.
    pub fn tool_mining_speed(&self) -> f32 {
        let Some(k) = self.key() else {
            return 1.0;
        };
        let short = k.strip_prefix("minecraft:").unwrap_or(k);
        if short == "shears" {
            return 5.0;
        }
        if short.starts_with("wooden_") {
            2.0
        } else if short.starts_with("stone_") {
            4.0
        } else if short.starts_with("iron_") {
            6.0
        } else if short.starts_with("diamond_") {
            8.0
        } else if short.starts_with("netherite_") {
            9.0
        } else if short.starts_with("golden_") {
            12.0
        } else {
            1.0
        }
    }

    /// Applies `amount` durability wear if this item is damageable.
    /// Returns `Some(true)` if the item broke (`damage >= max_durability`), `Some(false)` if damaged, or `None` if non-damageable.
    pub fn apply_durability_loss(&mut self, amount: u16) -> Option<bool> {
        let max_dur = self.max_durability()?;
        if amount == 0 {
            return Some(false);
        }
        self.damage = self.damage.saturating_add(amount);
        if self.damage >= max_dur {
            *self = Self::EMPTY;
            Some(true)
        } else {
            Some(false)
        }
    }

    /// Base melee attack damage when striking an entity with this item in main hand.
    pub const fn melee_attack_damage(&self) -> f32 {
        if self.is_empty() {
            return 4.0;
        }
        match self.item_id {
            item_id::WOODEN_SWORD | item_id::GOLDEN_SWORD => 4.5,
            item_id::STONE_SWORD => 5.5,
            item_id::IRON_SWORD => 6.5,
            item_id::DIAMOND_SWORD => 7.5,
            item_id::NETHERITE_SWORD => 8.5,
            item_id::WOODEN_PICKAXE | item_id::GOLDEN_PICKAXE => 3.0,
            item_id::STONE_PICKAXE => 3.5,
            item_id::IRON_PICKAXE => 4.5,
            item_id::DIAMOND_PICKAXE => 5.5,
            item_id::NETHERITE_PICKAXE => 6.5,
            item_id::WOODEN_AXE | item_id::GOLDEN_AXE => 7.0,
            item_id::STONE_AXE | item_id::IRON_AXE | item_id::DIAMOND_AXE => 9.0,
            item_id::NETHERITE_AXE => 10.0,
            _ => 4.0,
        }
    }

    /// Returns `Some((food_points, saturation_bonus))` if this item is edible in Survival!
    pub const fn food_nutrition(&self) -> Option<(i32, f32)> {
        if self.is_empty() {
            return None;
        }
        match self.item_id {
            item_id::APPLE => Some((4, 2.4)),
            item_id::GOLDEN_APPLE => Some((4, 9.6)),
            item_id::BREAD => Some((5, 6.0)),
            item_id::PORKCHOP => Some((3, 1.8)),
            item_id::COOKED_PORKCHOP => Some((8, 12.8)),
            item_id::BEEF => Some((3, 1.8)),
            item_id::COOKED_BEEF => Some((8, 12.8)),
            item_id::ROTTEN_FLESH => Some((4, 0.8)),
            _ => None,
        }
    }

    /// Returns `Some((armor_slot_idx, defense_points))` for wearable armor (`0=Boots, 1=Leggings, 2=Chestplate, 3=Helmet`).
    pub const fn armor_slot_and_defense(&self) -> Option<(usize, u8)> {
        if self.is_empty() {
            return None;
        }
        match self.item_id {
            item_id::LEATHER_BOOTS => Some((0, 1)),
            item_id::LEATHER_LEGGINGS => Some((1, 2)),
            item_id::LEATHER_CHESTPLATE => Some((2, 3)),
            item_id::LEATHER_HELMET => Some((3, 1)),
            item_id::IRON_BOOTS => Some((0, 2)),
            item_id::IRON_LEGGINGS => Some((1, 5)),
            item_id::IRON_CHESTPLATE => Some((2, 6)),
            item_id::IRON_HELMET => Some((3, 2)),
            item_id::DIAMOND_BOOTS => Some((0, 3)),
            item_id::DIAMOND_LEGGINGS => Some((1, 6)),
            item_id::DIAMOND_CHESTPLATE => Some((2, 8)),
            item_id::DIAMOND_HELMET => Some((3, 3)),
            _ => None,
        }
    }
}
