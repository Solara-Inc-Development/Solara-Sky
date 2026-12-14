use crate::enchantments::{ench_id, is_curse_enchantment};
use sky_data::generated_items;
use sky_data::generated_items::id as item_id;

pub const MAX_ITEM_ENCHANTMENTS: usize = 8;
pub const MAX_CUSTOM_NAME_BYTES: usize = 50;
pub const NO_POTION_ID: u8 = u8::MAX;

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

/// Zero-allocation `Copy` item stack representation (`item_id = 0` or `count = 0` represents empty).
/// Stores MC `26.3` `minecraft:damage`, `minecraft:repair_cost`, up to 8 `minecraft:enchantments` /
/// `minecraft:stored_enchantments`, `minecraft:potion_contents`, and up to 50-byte UTF-8
/// `minecraft:custom_name` inline.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ItemStack {
    pub item_id: u32,
    pub count: u8,
    pub damage: u16,
    pub repair_cost: u8,
    pub potion_id: u8,
    pub ench_count: u8,
    pub enchants: [(u8, u8); MAX_ITEM_ENCHANTMENTS],
    pub name_len: u8,
    pub custom_name: [u8; MAX_CUSTOM_NAME_BYTES],
}

impl Default for ItemStack {
    fn default() -> Self {
        Self::EMPTY
    }
}

impl ItemStack {
    pub const EMPTY: Self = Self {
        item_id: 0,
        count: 0,
        damage: 0,
        repair_cost: 0,
        potion_id: NO_POTION_ID,
        ench_count: 0,
        enchants: [(0, 0); MAX_ITEM_ENCHANTMENTS],
        name_len: 0,
        custom_name: [0; MAX_CUSTOM_NAME_BYTES],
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
                repair_cost: 0,
                potion_id: NO_POTION_ID,
                ench_count: 0,
                enchants: [(0, 0); MAX_ITEM_ENCHANTMENTS],
                name_len: 0,
                custom_name: [0; MAX_CUSTOM_NAME_BYTES],
            }
        }
    }

    pub const fn with_potion(item_id: u32, count: u8, potion_id: u8) -> Self {
        if item_id == 0 || count == 0 {
            Self::EMPTY
        } else {
            let mut s = Self::with_damage(item_id, count, 0);
            s.potion_id = potion_id;
            s
        }
    }

    /// Returns a copy of this stack with `count` updated while preserving damage, enchantments & custom name.
    pub const fn with_count(mut self, count: u8) -> Self {
        if self.item_id == 0 || count == 0 {
            Self::EMPTY
        } else {
            self.count = count;
            self
        }
    }

    #[inline]
    pub fn has_metadata(&self) -> bool {
        self.damage > 0
            || self.repair_cost > 0
            || self.ench_count > 0
            || self.name_len > 0
            || self.potion_id != NO_POTION_ID
    }

    #[inline]
    pub const fn potion_id_opt(&self) -> Option<u8> {
        if self.potion_id == NO_POTION_ID {
            None
        } else {
            Some(self.potion_id)
        }
    }

    #[inline]
    pub const fn is_potion_bottle(&self) -> bool {
        matches!(
            self.item_id,
            item_id::POTION | item_id::SPLASH_POTION | item_id::LINGERING_POTION
        )
    }

    #[inline]
    pub fn can_stack_with(&self, other: &Self) -> bool {
        !self.is_empty()
            && self.item_id == other.item_id
            && self.damage == other.damage
            && self.repair_cost == other.repair_cost
            && self.potion_id == other.potion_id
            && self.ench_count == other.ench_count
            && self.enchants == other.enchants
            && self.name_len == other.name_len
            && self.custom_name == other.custom_name
    }

    #[inline]
    pub fn has_enchantments(&self) -> bool {
        self.ench_count > 0
    }

    #[inline]
    pub fn is_enchanted_book(&self) -> bool {
        self.item_id == item_id::ENCHANTED_BOOK
    }

    #[inline]
    pub fn enchantments_slice(&self) -> &[(u8, u8)] {
        &self.enchants[..usize::from(self.ench_count).min(MAX_ITEM_ENCHANTMENTS)]
    }

    pub fn enchantment_level(&self, id: u8) -> u8 {
        self.enchantments_slice()
            .iter()
            .find(|&&(eid, _)| eid == id)
            .map(|&(_, lvl)| lvl)
            .unwrap_or(0)
    }

    pub fn add_enchantment(&mut self, id: u8, level: u8) {
        if self.is_empty() || level == 0 {
            return;
        }
        let n = usize::from(self.ench_count).min(MAX_ITEM_ENCHANTMENTS);
        for slot in &mut self.enchants[..n] {
            if slot.0 == id {
                slot.1 = level;
                return;
            }
        }
        if n < MAX_ITEM_ENCHANTMENTS {
            self.enchants[n] = (id, level);
            self.ench_count = (n + 1) as u8;
        }
    }

    pub fn clear_non_curse_enchantments(&mut self) {
        let mut kept = [(0u8, 0u8); MAX_ITEM_ENCHANTMENTS];
        let mut kept_n = 0usize;
        for &(eid, lvl) in self.enchantments_slice() {
            if is_curse_enchantment(eid) && kept_n < MAX_ITEM_ENCHANTMENTS {
                kept[kept_n] = (eid, lvl);
                kept_n += 1;
            }
        }
        self.enchants = kept;
        self.ench_count = kept_n as u8;
    }

    pub fn custom_name_str(&self) -> Option<&str> {
        let n = usize::from(self.name_len).min(MAX_CUSTOM_NAME_BYTES);
        if n == 0 {
            None
        } else {
            std::str::from_utf8(&self.custom_name[..n]).ok()
        }
    }

    pub fn set_custom_name(&mut self, name: &str) {
        let mut bytes = [0u8; MAX_CUSTOM_NAME_BYTES];
        let mut len = 0usize;
        for ch in name.chars() {
            let mut buf = [0u8; 4];
            let s = ch.encode_utf8(&mut buf);
            if len + s.len() > MAX_CUSTOM_NAME_BYTES {
                break;
            }
            bytes[len..len + s.len()].copy_from_slice(s.as_bytes());
            len += s.len();
        }
        self.custom_name = bytes;
        self.name_len = len as u8;
    }

    pub fn clear_custom_name(&mut self) {
        self.custom_name = [0; MAX_CUSTOM_NAME_BYTES];
        self.name_len = 0;
    }

    /// Vanilla Unbreaking durability mitigation check using a `0..=99` roll.
    /// Returns `true` if Unbreaking prevented durability loss on this use.
    pub fn unbreaking_negates_damage(&self, roll_0_to_99: u8, is_armor: bool) -> bool {
        let lvl = self.enchantment_level(ench_id::UNBREAKING);
        if lvl == 0 {
            return false;
        }
        let consume_chance_pct = if is_armor {
            60 + 40 / (u32::from(lvl) + 1)
        } else {
            100 / (u32::from(lvl) + 1)
        };
        u32::from(roll_0_to_99 % 100) >= consume_chance_pct
    }

    /// Repairs this item using `xp_points` if it has `Mending` and `damage > 0` (`2` durability per `1` XP).
    /// Returns `(repaired_durability, remaining_xp_points)`.
    pub fn apply_mending_xp(&mut self, xp_points: i32) -> (u16, i32) {
        if self.is_empty()
            || xp_points <= 0
            || self.damage == 0
            || self.enchantment_level(ench_id::MENDING) == 0
        {
            return (0, xp_points);
        }
        let max_repair = (xp_points.saturating_mul(2)).min(i32::from(self.damage)) as u16;
        let xp_used = (i32::from(max_repair) + 1) / 2;
        self.damage = self.damage.saturating_sub(max_repair);
        (max_repair, (xp_points - xp_used).max(0))
    }

    /// Returns the Vanilla Anvil material repair item ID for tools/weapons/armor (e.g. `iron_ingot` for iron gear).
    pub fn repair_material_item_id(&self) -> Option<u32> {
        let k = self.key()?;
        let short = k.strip_prefix("minecraft:").unwrap_or(k);
        if short.starts_with("wooden_") {
            Some(item_id::OAK_PLANKS)
        } else if short.starts_with("stone_") {
            Some(item_id::COBBLESTONE)
        } else if short.starts_with("iron_") || short.starts_with("chainmail_") {
            Some(item_id::IRON_INGOT)
        } else if short.starts_with("golden_") {
            Some(item_id::GOLD_INGOT)
        } else if short.starts_with("diamond_") {
            Some(item_id::DIAMOND)
        } else if short.starts_with("netherite_") {
            Some(item_id::NETHERITE_INGOT)
        } else if short.starts_with("leather_") {
            Some(item_id::LEATHER)
        } else {
            None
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
        if self.max_durability().is_some()
            || self.item_id == item_id::ENCHANTED_BOOK
            || self.item_id == item_id::WATER_BUCKET
            || self.item_id == item_id::LAVA_BUCKET
            || self.is_potion_bottle()
        {
            return 1;
        }
        match generated_items::by_id(self.item_id).map(|d| d.key) {
            Some(
                "minecraft:ender_pearl"
                | "minecraft:snowball"
                | "minecraft:egg"
                | "minecraft:bucket",
            ) => 16,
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

    /// Melee attack damage when striking an entity with this item in main hand (includes `Sharpness`).
    pub fn melee_attack_damage(&self) -> f32 {
        if self.is_empty() {
            return 4.0;
        }
        let base = match self.item_id {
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
        };
        let sharp = self.enchantment_level(ench_id::SHARPNESS);
        if sharp > 0 {
            base + 0.5 * f32::from(sharp) + 0.5
        } else {
            base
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
            item_id::CARROT => Some((3, 3.6)),
            item_id::POTATO => Some((1, 0.6)),
            item_id::BAKED_POTATO => Some((5, 6.0)),
            item_id::BEETROOT => Some((1, 1.2)),
            item_id::PORKCHOP => Some((3, 1.8)),
            item_id::COOKED_PORKCHOP => Some((8, 12.8)),
            item_id::BEEF => Some((3, 1.8)),
            item_id::COOKED_BEEF => Some((8, 12.8)),
            item_id::MUTTON => Some((2, 1.2)),
            item_id::COOKED_MUTTON => Some((6, 9.6)),
            item_id::CHICKEN => Some((2, 1.2)),
            item_id::COOKED_CHICKEN => Some((6, 7.2)),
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
