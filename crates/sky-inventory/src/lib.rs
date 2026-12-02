//! Player inventories, item stacks, and survival crafting recipes for Solara-Sky.

pub mod container;
pub mod datapack;
pub mod item_stack;
pub mod player_inventory;
pub mod recipes;

pub use container::{ClickMode, MenuKind, WindowSlotView, match_crafting_grid};
pub use datapack::{RuntimeDataPack, RuntimeRecipe, RuntimeRecipeKind, SmeltStationKind};
pub use item_stack::{ItemStack, ToolCategory, ToolTier};
pub use player_inventory::PlayerInventory;

#[cfg(test)]
mod tests {
    use super::*;
    use sky_data::generated_items::id as item_id;

    #[test]
    fn tool_durability_depletes_and_breaks_at_max_damage() {
        let mut pick = ItemStack::new(item_id::WOODEN_PICKAXE, 1);
        assert_eq!(pick.max_durability(), Some(59));
        assert_eq!(
            pick.tool_category_and_tier(),
            (ToolCategory::Pickaxe, ToolTier::WoodOrGold)
        );
        assert_eq!(pick.apply_durability_loss(58), Some(false));
        assert_eq!(pick.damage, 58);
        assert!(!pick.is_empty());
        assert_eq!(pick.apply_durability_loss(1), Some(true));
        assert!(pick.is_empty());
    }

    #[test]
    fn inventory_merges_partial_stacks_and_crafts_tools() {
        let mut inv = PlayerInventory::new_empty();
        assert_eq!(
            inv.insert(ItemStack::new(item_id::OAK_LOG, 40)),
            ItemStack::EMPTY
        );
        assert_eq!(
            inv.insert(ItemStack::new(item_id::OAK_LOG, 40)),
            ItemStack::EMPTY
        );
        assert_eq!(inv.main[0], ItemStack::new(item_id::OAK_LOG, 64));
        assert_eq!(inv.main[1], ItemStack::new(item_id::OAK_LOG, 16));

        // Craft oak_planks -> stick -> wooden_sword!
        assert_eq!(
            inv.craft_recipe("oak_planks").expect("planks"),
            ItemStack::new(item_id::OAK_PLANKS, 4)
        );
        assert_eq!(
            inv.craft_recipe("oak_planks").expect("planks 2"),
            ItemStack::new(item_id::OAK_PLANKS, 4)
        );
        assert_eq!(
            inv.craft_recipe("stick").expect("sticks"),
            ItemStack::new(item_id::STICK, 4)
        );
        let crafted_sword = inv.craft_recipe("wooden_sword").expect("wooden sword");
        assert_eq!(crafted_sword, ItemStack::new(item_id::WOODEN_SWORD, 1));
        assert_eq!(crafted_sword.max_stack_size(), 1);
    }

    #[test]
    fn container_click_crafting_chest_transfer_and_drag_split() {
        let mut inv = PlayerInventory::new_empty();
        inv.main[9] = ItemStack::new(item_id::OAK_PLANKS, 8);
        let mut chest_slots = [ItemStack::EMPTY; 27];
        let mut craft_grid = [ItemStack::EMPTY; 9];
        let mut carried = ItemStack::EMPTY;
        let mut drag_slots = Vec::new();
        let mut drag_button = 0u8;

        // 1. 2x2 Player Inventory Crafting Table (oak_planks in 1..=4 -> crafting_table)
        {
            let mut view = WindowSlotView {
                menu: MenuKind::Player,
                player_inv: &mut inv,
                container_slots: &mut [],
                craft_grid: &mut craft_grid,
                carried: &mut carried,
                drag_slots: &mut drag_slots,
                drag_button: &mut drag_button,
            };
            // Right-click drag split 4 planks across 2x2 grid slots 1..=4
            view.apply_click(9, 0, ClickMode::Pickup); // pick up 8 planks
            view.apply_click(-999, 4, ClickMode::QuickCraft); // start right-drag (button 1 << 2)
            for s in 1..=4 {
                view.apply_click(s, 5, ClickMode::QuickCraft);
            }
            view.apply_click(-999, 6, ClickMode::QuickCraft); // finish right-drag -> 1 plank each, 4 left on cursor
            assert_eq!(view.carried.count, 4);
            assert_eq!(view.get_slot(0), ItemStack::new(item_id::CRAFTING_TABLE, 1));
            view.apply_click(0, 0, ClickMode::QuickMove); // shift-click crafted table into inventory
            assert_eq!(view.get_slot(0), ItemStack::EMPTY);
        }
        assert!(inv.count_item(item_id::CRAFTING_TABLE) == 1);

        // 2. Chest QuickMove deposit & withdraw
        let mut view = WindowSlotView {
            menu: MenuKind::Chest,
            player_inv: &mut inv,
            container_slots: &mut chest_slots,
            craft_grid: &mut craft_grid,
            carried: &mut carried,
            drag_slots: &mut drag_slots,
            drag_button: &mut drag_button,
        };
        let table_slot = (27..63)
            .find(|&s| view.get_slot(s).item_id == item_id::CRAFTING_TABLE)
            .expect("table in player inv");
        view.apply_click(table_slot as i16, 0, ClickMode::QuickMove);
        assert_eq!(view.get_slot(0), ItemStack::new(item_id::CRAFTING_TABLE, 1));
    }

    #[test]
    fn runtime_datapack_loads_recipes_tags_and_block_loot_tables() {
        let dir = std::env::temp_dir().join(format!("solara-sky-dp-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("data/minecraft/tags/item")).expect("mkdir tags");
        std::fs::create_dir_all(dir.join("data/minecraft/recipe")).expect("mkdir recipes");
        std::fs::create_dir_all(dir.join("data/minecraft/loot_table/blocks")).expect("mkdir loot");

        std::fs::write(
            dir.join("data/minecraft/tags/item/planks.json"),
            r#"{"values": ["minecraft:oak_planks", "minecraft:birch_planks"]}"#,
        )
        .expect("write tag");
        std::fs::write(
            dir.join("data/minecraft/recipe/birch_chest.json"),
            r####"{"type":"minecraft:crafting_shaped","category":"misc","pattern":["###","# #","###"],"key":{"#":"#minecraft:planks"},"result":{"id":"minecraft:chest","count":1}}"####,
        )
        .expect("write shaped");
        std::fs::write(
            dir.join("data/minecraft/recipe/smelt_copper.json"),
            r#"{"type":"minecraft:smelting","category":"misc","ingredient":"minecraft:raw_copper","result":{"id":"minecraft:copper_ingot"},"experience":0.7,"cookingtime":200}"#,
        )
        .expect("write smelt");
        std::fs::write(
            dir.join("data/minecraft/loot_table/blocks/stone.json"),
            r#"{"type":"minecraft:block","pools":[{"rolls":1,"entries":[{"type":"minecraft:alternatives","children":[{"type":"minecraft:item","name":"minecraft:stone","conditions":[{"condition":"minecraft:match_tool","predicate":{"predicates":{"minecraft:enchantments":[{"enchantments":"minecraft:silk_touch"}]}}}]},{"type":"minecraft:item","name":"minecraft:cobblestone"}]}]}]}"#,
        )
        .expect("write loot");

        let dp = RuntimeDataPack::load_from_path(&dir).expect("load datapack");
        assert!(dp.from_external_data);
        assert_eq!(dp.recipes.len(), 2);

        // 3x3 ring of birch_planks (resolved via #minecraft:planks tag) crafts a chest!
        let mut grid = [ItemStack::EMPTY; 9];
        for (i, slot) in grid.iter_mut().enumerate() {
            if i != 4 {
                *slot = ItemStack::new(item_id::BIRCH_PLANKS, 1);
            }
        }
        assert_eq!(
            dp.match_crafting_grid(&grid, 3, 3),
            Some(ItemStack::new(item_id::CHEST, 1))
        );

        let smelted = dp
            .match_smelting(SmeltStationKind::Furnace, item_id::RAW_COPPER)
            .expect("copper smelting");
        assert_eq!(smelted.0, ItemStack::new(item_id::COPPER_INGOT, 1));
        assert_eq!(smelted.1, 200);

        let no_silk = dp
            .evaluate_block_drops("minecraft:stone", None, false, 0, 42)
            .expect("stone loot");
        assert_eq!(no_silk, vec![ItemStack::new(item_id::COBBLESTONE, 1)]);
        let with_silk = dp
            .evaluate_block_drops("minecraft:stone", None, true, 0, 42)
            .expect("stone silk");
        assert_eq!(with_silk, vec![ItemStack::new(item_id::STONE, 1)]);

        let _ = std::fs::remove_dir_all(&dir);
    }
}
