//! Persistent Chest storage and tick-driven Furnace smelting block entities for Solara-Sky.

pub mod brewing_stand;
pub mod chest;
pub mod furnace;

pub use brewing_stand::{
    BREWING_FUEL_USES_PER_POWDER, BREWING_TOTAL_TIME_TICKS, BrewingStandBlockEntity,
};
pub use chest::{CHEST_SLOTS, ChestBlockEntity};
pub use furnace::{COOK_DURATION_TICKS, FurnaceBlockEntity, fuel_burn_ticks, smelt_output_for};

#[cfg(test)]
mod tests {
    use super::*;
    use sky_data::generated_items::id as item_id;
    use sky_inventory::ItemStack;

    #[test]
    fn chest_deposits_and_furnace_smelts_raw_iron_into_ingots() {
        let mut chest = ChestBlockEntity::new();
        assert_eq!(
            chest.deposit(ItemStack::new(item_id::DIAMOND, 12)),
            ItemStack::EMPTY
        );
        assert_eq!(
            chest.withdraw_first(),
            Some(ItemStack::new(item_id::DIAMOND, 12))
        );

        let mut furnace = FurnaceBlockEntity::new();
        assert_eq!(furnace.interact(ItemStack::new(item_id::RAW_IRON, 2)).0, 2);
        assert_eq!(furnace.interact(ItemStack::new(item_id::COAL, 1)).0, 1);
        let mut smelted = false;
        for _ in 0..COOK_DURATION_TICKS {
            smelted |= furnace.tick_smelt();
        }
        assert!(smelted);
        assert_eq!(
            furnace.interact(ItemStack::EMPTY).1,
            Some(ItemStack::new(item_id::IRON_INGOT, 1))
        );
    }

    #[test]
    fn brewing_stand_consumes_fuel_and_brews_awkward_potion() {
        let mut stand = BrewingStandBlockEntity::new();
        stand.items[0] = ItemStack::with_potion(item_id::POTION, 1, 0);
        stand.items[3] = ItemStack::new(item_id::NETHER_WART, 1);
        stand.items[4] = ItemStack::new(item_id::BLAZE_POWDER, 1);

        let mut finished = false;
        for _ in 0..(BREWING_TOTAL_TIME_TICKS + 2) {
            let (_chg, done) = stand.tick_brew();
            if done {
                finished = true;
                break;
            }
        }
        assert!(finished);
        assert_eq!(stand.items[0].potion_id_opt(), Some(3));
        assert!(stand.items[3].is_empty());
        assert_eq!(stand.fuel, BREWING_FUEL_USES_PER_POWDER - 1);
    }
}
