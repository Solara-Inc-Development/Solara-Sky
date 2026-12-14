//! Tick-driven Vanilla `26.3` `BrewingStandBlockEntity` with Blaze Powder fuel, `400`-tick brew
//! timer, `3` potion bottle slots, and `1` reagent ingredient slot.

use sky_data::generated_items::id as item_id;
use sky_inventory::{ItemStack, brew_transform};

pub const BREWING_TOTAL_TIME_TICKS: u16 = 400;
pub const BREWING_FUEL_USES_PER_POWDER: u16 = 20;

/// Persistent state for a placed `minecraft:brewing_stand` block entity.
#[derive(Debug, Clone)]
pub struct BrewingStandBlockEntity {
    /// `0..3` bottle slots, `3` reagent slot, `4` Blaze Powder fuel slot.
    pub items: [ItemStack; 5],
    pub brew_time: u16,
    pub total_brew_time: u16,
    pub fuel: u16,
    pub total_fuel: u16,
    pub active_reagent_item: u32,
}

impl Default for BrewingStandBlockEntity {
    fn default() -> Self {
        Self::new()
    }
}

impl BrewingStandBlockEntity {
    pub const fn new() -> Self {
        Self {
            items: [ItemStack::EMPTY; 5],
            brew_time: 0,
            total_brew_time: BREWING_TOTAL_TIME_TICKS,
            fuel: 0,
            total_fuel: BREWING_FUEL_USES_PER_POWDER,
            active_reagent_item: 0,
        }
    }

    /// Returns `true` if the current reagent can brew at least 1 bottle in `0..3`.
    pub fn is_brewable(&self) -> bool {
        let reagent = self.items[3];
        if reagent.is_empty() {
            return false;
        }
        (0..3).any(|idx| brew_transform(self.items[idx], reagent.item_id).is_some())
    }

    /// Consumes 1 Blaze Powder from slot `4` when fuel is empty (`+20` uses). Returns `true` if consumed.
    pub fn try_consume_fuel(&mut self) -> bool {
        if self.fuel == 0
            && !self.items[4].is_empty()
            && self.items[4].item_id == item_id::BLAZE_POWDER
            && self.is_brewable()
        {
            self.fuel = BREWING_FUEL_USES_PER_POWDER;
            self.total_fuel = BREWING_FUEL_USES_PER_POWDER;
            self.items[4].count -= 1;
            if self.items[4].count == 0 {
                self.items[4] = ItemStack::EMPTY;
            }
            return true;
        }
        false
    }

    /// Advances brewing by 1 server tick (`50 ms`).
    /// Returns `(progress_or_fuel_changed, finished_brew)`.
    pub fn tick_brew(&mut self) -> (bool, bool) {
        let mut changed = self.try_consume_fuel();
        let can_brew = self.is_brewable();

        if self.brew_time > 0 {
            if !can_brew || self.items[3].item_id != self.active_reagent_item {
                self.brew_time = 0;
                self.active_reagent_item = 0;
                return (true, false);
            }
            self.brew_time -= 1;
            changed = true;
            if self.brew_time == 0 {
                let reagent_id = self.items[3].item_id;
                for bottle in self.items.iter_mut().take(3) {
                    if let Some(next_bottle) = brew_transform(*bottle, reagent_id) {
                        *bottle = next_bottle;
                    }
                }
                self.items[3].count -= 1;
                if self.items[3].count == 0 {
                    self.items[3] = ItemStack::EMPTY;
                }
                self.active_reagent_item = 0;
                return (true, true);
            }
        } else if can_brew && self.fuel > 0 {
            self.fuel -= 1;
            self.brew_time = BREWING_TOTAL_TIME_TICKS;
            self.total_brew_time = BREWING_TOTAL_TIME_TICKS;
            self.active_reagent_item = self.items[3].item_id;
            changed = true;
        }

        (changed, false)
    }

    pub fn non_empty_drops(&self) -> Vec<ItemStack> {
        self.items
            .iter()
            .copied()
            .filter(|s| !s.is_empty())
            .collect()
    }
}
