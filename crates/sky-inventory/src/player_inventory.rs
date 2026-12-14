use crate::enchantments::ench_id;
use crate::item_stack::ItemStack;
use crate::recipes::find_recipe;
use sky_data::generated_items::id as item_id;

pub const HOTBAR_SLOTS: usize = 9;
pub const MAIN_INVENTORY_SLOTS: usize = 36;
pub const ARMOR_SLOTS: usize = 4;

/// 36-slot main player inventory (`0..9` hotbar, `9..36` storage) + armor + offhand.
#[derive(Debug, Clone)]
pub struct PlayerInventory {
    pub main: [ItemStack; MAIN_INVENTORY_SLOTS],
    pub armor: [ItemStack; ARMOR_SLOTS],
    pub offhand: ItemStack,
    pub selected_hotbar: usize,
}

impl Default for PlayerInventory {
    fn default() -> Self {
        Self::new_starter_kit()
    }
}

impl PlayerInventory {
    pub fn new_empty() -> Self {
        Self {
            main: [ItemStack::EMPTY; MAIN_INVENTORY_SLOTS],
            armor: [ItemStack::EMPTY; ARMOR_SLOTS],
            offhand: ItemStack::EMPTY,
            selected_hotbar: 0,
        }
    }

    pub fn new_starter_kit() -> Self {
        let mut inv = Self::new_empty();
        let starter_hotbar = [
            ItemStack::new(item_id::STONE, 64),
            ItemStack::new(item_id::COBBLESTONE, 64),
            ItemStack::new(item_id::OAK_PLANKS, 64),
            ItemStack::new(item_id::OAK_LOG, 64),
            ItemStack::new(item_id::DIRT, 64),
            ItemStack::new(item_id::GRASS_BLOCK, 64),
            ItemStack::new(item_id::SAND, 64),
            ItemStack::new(item_id::GLASS, 64),
            ItemStack::new(item_id::GLOWSTONE, 64),
        ];
        inv.main[..HOTBAR_SLOTS].copy_from_slice(&starter_hotbar);
        // Survival adventure supplies in backpack slots 9..15
        inv.main[9] = ItemStack::new(item_id::WOODEN_PICKAXE, 1);
        inv.main[10] = ItemStack::new(item_id::WOODEN_SWORD, 1);
        inv.main[11] = ItemStack::new(item_id::BREAD, 8);
        inv.main[12] = ItemStack::new(item_id::TORCH, 16);
        inv.main[13] = ItemStack::new(item_id::BOW, 1);
        inv.main[14] = ItemStack::new(item_id::ARROW, 16);
        inv
    }

    pub fn held_stack(&self) -> ItemStack {
        self.main[self.selected_hotbar.min(HOTBAR_SLOTS - 1)]
    }

    pub fn count_item(&self, target_item: u32) -> u32 {
        self.main
            .iter()
            .filter(|s| !s.is_empty() && s.item_id == target_item)
            .map(|s| u32::from(s.count))
            .sum()
    }

    /// Consumes `amount` items from `slot_idx`, returning the updated `ItemStack` in that slot.
    pub fn consume_slot(&mut self, slot_idx: usize, amount: u8) -> Option<ItemStack> {
        let slot = self.main.get_mut(slot_idx)?;
        if slot.is_empty() || slot.count < amount {
            return None;
        }
        slot.count -= amount;
        if slot.count == 0 {
            *slot = ItemStack::EMPTY;
        }
        Some(*slot)
    }

    /// Removes `amount` total items of `target_item` across `main` slots. Returns `true` on success.
    pub fn consume_item(&mut self, target_item: u32, mut amount: u8) -> bool {
        if self.count_item(target_item) < u32::from(amount) {
            return false;
        }
        for slot in &mut self.main {
            if amount == 0 {
                break;
            }
            if !slot.is_empty() && slot.item_id == target_item {
                let take = slot.count.min(amount);
                slot.count -= take;
                amount -= take;
                if slot.count == 0 {
                    *slot = ItemStack::EMPTY;
                }
            }
        }
        true
    }

    /// Crafts a named `SimpleRecipe` by consuming ingredients from `main` and inserting the output!
    pub fn craft_recipe(&mut self, recipe_name: &str) -> Result<ItemStack, &'static str> {
        let Some(recipe) = find_recipe(recipe_name) else {
            return Err("Unknown recipe (try /recipes).");
        };
        if self.count_item(recipe.input_a.0) < u32::from(recipe.input_a.1) {
            return Err("Not enough primary crafting materials in inventory.");
        }
        if let Some((item_b, cnt_b)) = recipe.input_b
            && self.count_item(item_b) < u32::from(cnt_b)
        {
            return Err("Not enough secondary crafting materials (e.g. sticks/coal).");
        }
        let _ = self.consume_item(recipe.input_a.0, recipe.input_a.1);
        if let Some((item_b, cnt_b)) = recipe.input_b {
            let _ = self.consume_item(item_b, cnt_b);
        }
        let leftover = self.insert(recipe.output);
        if !leftover.is_empty() {
            return Err("Crafted item partially overflowed full inventory.");
        }
        Ok(recipe.output)
    }

    /// Inserts as much of `stack` as fits into existing partial stacks then empty slots.
    /// Returns the leftover `ItemStack` (`EMPTY` when fully inserted).
    pub fn insert(&mut self, mut stack: ItemStack) -> ItemStack {
        if stack.is_empty() {
            return ItemStack::EMPTY;
        }
        let max_stack = stack.max_stack_size();

        // 1. Merge into matching un-enchanted, undamaged, unnamed partial stacks
        if !stack.has_metadata() && max_stack > 1 {
            for slot in &mut self.main {
                if slot.item_id == stack.item_id && !slot.has_metadata() && slot.count < max_stack {
                    let space = max_stack - slot.count;
                    let moved = space.min(stack.count);
                    slot.count += moved;
                    stack.count -= moved;
                    if stack.count == 0 {
                        return ItemStack::EMPTY;
                    }
                }
            }
        }

        // 2. Fill empty slots (preserving enchantments, damage, repair_cost & custom_name)
        for slot in &mut self.main {
            if slot.is_empty() {
                let moved = max_stack.min(stack.count);
                *slot = stack.with_count(moved);
                stack.count -= moved;
                if stack.count == 0 {
                    return ItemStack::EMPTY;
                }
            }
        }

        stack
    }

    pub fn clear(&mut self) {
        self.main.fill(ItemStack::EMPTY);
        self.armor.fill(ItemStack::EMPTY);
        self.offhand = ItemStack::EMPTY;
    }

    /// Equips a wearable armor item into `self.armor[0..4]`, returning `(armor_slot_idx, previous_piece)`.
    pub fn equip_armor(&mut self, piece: ItemStack) -> Option<(usize, ItemStack)> {
        let (armor_idx, _) = piece.armor_slot_and_defense()?;
        let prev = self.armor[armor_idx];
        self.armor[armor_idx] = piece.with_count(1);
        Some((armor_idx, prev))
    }

    /// Applies durability wear to the active main-hand hotbar slot (`0..9`), respecting `Unbreaking`.
    /// Returns `Some((slot_idx, updated_stack, broke))` when the held item actually lost durability.
    pub fn damage_held_item(&mut self, amount: u16) -> Option<(usize, ItemStack, bool)> {
        self.damage_held_item_with_roll(amount, 0)
    }

    pub fn damage_held_item_with_roll(
        &mut self,
        amount: u16,
        roll_0_to_99: u8,
    ) -> Option<(usize, ItemStack, bool)> {
        let idx = self.selected_hotbar.min(HOTBAR_SLOTS - 1);
        if self.main[idx].unbreaking_negates_damage(roll_0_to_99, false) {
            return None;
        }
        let broke = self.main[idx].apply_durability_loss(amount)?;
        Some((idx, self.main[idx], broke))
    }

    /// Applies durability wear to all equipped armor pieces (`36..40` wire slots), respecting `Unbreaking`.
    /// Returns `(wire_slot, updated_stack, broke)` for each worn piece that lost durability.
    pub fn damage_armor_pieces(&mut self, amount: u16) -> Vec<(usize, ItemStack, bool)> {
        self.damage_armor_pieces_with_roll(amount, 0)
    }

    pub fn damage_armor_pieces_with_roll(
        &mut self,
        amount: u16,
        roll_base: u8,
    ) -> Vec<(usize, ItemStack, bool)> {
        let mut updates = Vec::new();
        for (idx, piece) in self.armor.iter_mut().enumerate() {
            if piece.unbreaking_negates_damage(roll_base.wrapping_add((idx as u8) * 29), true) {
                continue;
            }
            if let Some(broke) = piece.apply_durability_loss(amount) {
                updates.push((36 + idx, *piece, broke));
            }
        }
        updates
    }

    /// Total equipped armor defense points (`0..=20`).
    pub fn total_armor_points(&self) -> u8 {
        self.armor
            .iter()
            .filter_map(|s| s.armor_slot_and_defense().map(|(_, pts)| pts))
            .sum::<u8>()
            .min(20)
    }

    /// Total Enchantment Protection Factor (`EPF`, capped at `20` = `80%` extra damage mitigation) from `Protection`.
    pub fn total_protection_epf(&self) -> u8 {
        self.armor
            .iter()
            .map(|s| s.enchantment_level(ench_id::PROTECTION))
            .sum::<u8>()
            .min(20)
    }

    /// Combined fall-damage EPF (`Protection` + `3 * Feather Falling` on boots, capped at `20` = `80%` mitigation).
    pub fn fall_protection_epf(&self) -> u8 {
        let prot = self.total_protection_epf();
        let ff = self.armor[0]
            .enchantment_level(ench_id::FEATHER_FALLING)
            .saturating_mul(3);
        prot.saturating_add(ff).min(20)
    }

    /// Repairs damaged worn armor / held / offhand items with `Mending` using `xp_points`.
    /// Returns `(remaining_xp_points, updated_wire_slots)` where `wire_slots` uses player inventory slot IDs (`0..9` hotbar, `36..40` armor, `40` offhand).
    pub fn apply_mending_xp(&mut self, mut xp_points: i32) -> (i32, Vec<(usize, ItemStack)>) {
        let mut updated = Vec::new();
        if xp_points <= 0 {
            return (xp_points, updated);
        }
        let sel = self.selected_hotbar.min(HOTBAR_SLOTS - 1);
        let (repaired, rem) = self.main[sel].apply_mending_xp(xp_points);
        if repaired > 0 {
            xp_points = rem;
            updated.push((sel, self.main[sel]));
        }
        if xp_points > 0 {
            let (repaired, rem) = self.offhand.apply_mending_xp(xp_points);
            if repaired > 0 {
                xp_points = rem;
                updated.push((40, self.offhand));
            }
        }
        for (idx, piece) in self.armor.iter_mut().enumerate() {
            if xp_points <= 0 {
                break;
            }
            let (repaired, rem) = piece.apply_mending_xp(xp_points);
            if repaired > 0 {
                xp_points = rem;
                updated.push((36 + idx, *piece));
            }
        }
        (xp_points, updated)
    }
}
