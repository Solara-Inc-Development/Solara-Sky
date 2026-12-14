# CHANGELOG.md — Solara-Sky Development History

All notable milestones, architectural additions, and verified changes in `Solara-Sky` are documented in this file.

---

## [Phase 20 — Boats, Minecarts & Rails, Horses/Donkeys/Mules, Leads & Fishing] — 2026-12-15
### Added
- Created `crates/sky-entity/src/vehicle.rs` (`VehicleKind`, `WorldVehicle`) supporting all wood Boats & Chest Boats (`max_passengers = 2` / `1`, water buoyancy & paddling speed) and Minecarts (`Regular`, `Chest`, `Furnace`, `TNT`, `Hopper`) with rail snapping, powered-rail boost, detector-rail activation, and activator-rail rider ejection; extended `MobKind` & `WorldMob` in `mob.rs` with `Horse`, `Donkey`, and `Mule` (temper/taming, golden carrot/apple/hay feeding, coat variants, saddle/horse armor/chest state, and elastic `step_leash_pull` + 10-block snap).
- Extended `crates/sky-world/src/placement.rs` with `is_rail_name` (`rail`, `powered_rail`, `detector_rail`, `activator_rail`), passability, curve/slope shape solver (`compute_rail_shape`), and neighbor track updates, plus fallback crafting recipes in `crates/sky-inventory/src/container.rs` (`oak_boat`, `minecart`, `rail`, `powered_rail`, `detector_rail`, `activator_rail`, `fishing_rod`, `lead`).
- Created `WorldFishingHook` (`FISHING_BOBBER = 160`) in `crates/sky-projectile/src/lib.rs` with cast trajectory, water bobbing, `Lure`-scaled bite countdown, and vanilla-weighted loot/XP drops.
- Added bytecode-verified MC `26.3` encoders/decoders in `crates/sky-protocol/{entities.rs,survival.rs}`: `encode_set_passengers` (`0x6D`), `encode_set_entity_link` (`0x66`), `encode_set_equipment` (`0x68`), `encode_mount_screen_open` (`0x2A`), `encode_move_vehicle` (`0x3A`) / `decode_move_vehicle` (`0x22`), `decode_paddle_boat` (`0x23`), `player_command_action` + `decode_player_command` (`0x2A`), and `Boat`/`FishingHook`/`Horse`/`Donkey`/`Mule` metadata codecs (`SET_ENTITY_DATA`).
- Wired vehicle spawning/mounting/paddling/movement, Equine taming/saddling/armor/chest/`MOUNT_SCREEN_OPEN` window clicks (`apply_mount_click`), `SHIFT` dismount, `LEAD` attach/detach/snap, fishing cast/bite/reel + SFX in `sky-server` (`world_state.rs`, `tick.rs`, `net.rs`, `sounds.rs`) and `/spawnmob horse|donkey|mule` in `sky-command`, expanding automated tests to **`67/67`** passing (`0` warnings) + all 5 live E2E smoke modes passing.

---

## [Phase 19 — Brewing Stand, All `40` Vanilla Effects, Splash/Lingering Potions & Tipped Arrows] — 2026-12-15 (`1d40cb5`)
### Added
- Expanded `crates/sky-effects/src/lib.rs` to cover all `40/40` MC `26.3` `Registries.MOB_EFFECT` entries (`0..=39`) and all `46/46` `Registries.POTION` definitions (`0..=45`: `WATER` through `INFESTED`), plus `EffectTickOutcome`, `PlayerEffects` combat/mining/vitals modifiers (`melee_damage_bonus`, `mining_speed_multiplier`, `has_fire_resistance`, `has_water_breathing`, `has_slow_falling`, `has_invisibility`, `has_glowing`, `fall_distance_reduction`, `health_boost_bonus`, `tick_detailed`).
- Added `crates/sky-inventory/src/brewing.rs` implementing the full MC `26.3` Brewing Stand recipe graph (`is_potion_bottle`, `is_brewing_fuel`, `is_brewing_reagent`, `brew_transform` for base mixes, `redstone` extend, `glowstone_dust` amplify, `fermented_spider_eye` corruptions, `gunpowder` -> `splash_potion`, `dragon_breath` -> `lingering_potion`) plus `tipped_arrow` imbue crafting (`8 arrow + 1 lingering_potion -> 8 tipped_arrow`) and fallback `brewing_stand`/`glass_bottle`/`blaze_powder` recipes in `container.rs`.
- Added `crates/sky-block-entity/src/brewing_stand.rs` (`BrewingStandBlockEntity`: `5`-slot `[ItemStack; 5]`, `400`-tick brew timer, `20`-use Blaze Powder fuel, `tick_brew`) and `MenuKind::BrewingStand` (`menu_type = 11`).
- Extended `ItemStack` (`sky-inventory`), `WireItemStack` (`DATA_COMPONENT_POTION_CONTENTS_ID = 53`), `encode_entity_metadata_with_effects` (`0x20` invisible, `0x40` glowing), `encode_area_effect_cloud_metadata` (radius, waiting, `entity_effect=28` + ARGB particle), `encode_tipped_arrow_metadata` (effect color), and `encode_thrown_potion_metadata` in `crates/sky-protocol`.
- Added `WorldThrownPotion` (`SPLASH_POTION` `108` / `LINGERING_POTION` `109`), `WorldAreaEffectCloud` (`AREA_EFFECT_CLOUD` `3` shrinking smoothly over `600` ticks after `10`-tick wait), and `WorldArrow::potion_id` in `crates/sky-projectile`, plus `max_health`/`absorption`/`heal_amount`/`update_movement_with_modifiers` in `crates/sky-entity/src/vitals.rs`.
- Wired `brewing_stands`, `thrown_potions`, `area_clouds`, Brewing Stand `OPEN_SCREEN`/`CONTAINER_CLICK`/`CONTAINER_SET_DATA` (`0..=3`), potion drinking, `glass_bottle` water fill, splash/lingering potion throwing, `LEVEL_EVENT(2002)` splash bursts, `/give [player] potion|splash_potion|lingering_potion|tipped_arrow <potion_name>`, and all `40` `/effect` completions (`sky-command` & `sky-server`), expanding automated tests to **`64/64`** passing (`0` warnings) + all 5 live E2E smoke modes passing.

---

## [Phase 18 — Stage 1 Finale: Enchanting Table, Anvil, Grindstone, Core Enchantments, XP Orbs, Farming & Animal Breeding] — 2026-12-14 (`e4d392e`)
### Added
- Added `crates/sky-inventory/src/enchantments.rs` implementing exact MC `26.3` `minecraft:enchantment` registry IDs (`0..=42`), `5x5x2` bookshelf ring power calculation (`0..=15` with inner-ring air-gap verification), deterministic seed-based Enchanting Table 3-offer generation, Anvil combining/material repair/enchanted book application/renaming + prior-work penalty (`compute_anvil_output`), and Grindstone disenchant/repair + XP refund (`compute_grindstone_output`).
- Upgraded `ItemStack` in `crates/sky-inventory/src/item_stack.rs` as zero-allocation `Copy` with inline `enchants: [(u8, u8); 8]`, `custom_name: [u8; 50]`, `repair_cost: u8`, `Unbreaking` wear negation, `Mending` XP-to-durability repair, `Sharpness` melee bonus, and crop food values; extended `MenuKind` & `WindowSlotView` in `container.rs` for `Anvil` (`8`), `Enchantment` (`13`), and `Grindstone` (`15`) plus fallback recipes (`enchanting_table`, `bookshelf`, `anvil`, `grindstone`, `shears`, hoes, `bread`, `bone_meal`).
- Added full MC `26.3` `DATA_COMPONENT_TYPE` item wire serialization (`damage=3`, `custom_name=6`, `enchantments=13`, `repair_cost=19`, `stored_enchantments=45`), `c2s::CONTAINER_BUTTON_CLICK` (`0x11`), `c2s::RENAME_ITEM` (`0x31`), `c2s::INTERACT` (`0x1A` with `LpVec3` decoding), `s2c::ENTITY_EVENT` (`0x22`), `encode_entity_metadata_ageable` (`DATA_BABY_ID=16`, Sheep `DATA_WOOL_ID=18`), and `encode_experience_orb_metadata` (`DATA_VALUE=8`) in `crates/sky-protocol`.
- Added `crates/sky-entity/src/xp_orb.rs` (`WorldXpOrb`, `entity_type=50`, 8-block magnetic homing + 1.45-block collection), extended `WorldMob` (`is_baby`, `grow_up_ticks`, `love_ticks`, `breed_cooldown`, `sheared`, `regrow_wool_ticks`, breeding food checks, shearing), and added `Protection`/`Feather Falling` EPF mitigation in `vitals.rs` and `Power` arrow scaling in `sky-projectile`.
- Added `crates/sky-world/src/farming.rs` (hoe tilling, `±4` water hydration & dry reversion, `wheat`/`carrots`/`potatoes`/`beetroots` planting, random-tick crop growth, Bone Meal acceleration, `Fortune` crop & ore multipliers, `ore_mining_xp`), `Efficiency` mining speed in `mining.rs`, and Anvil/Grindstone directional placement in `placement.rs`.
- Wired Enchanting Table, Anvil (`12%` degradation), Grindstone, `/enchant` (plus Brigadier Tab completion in `sky-command`), `INTERACT` breeding/shearing, magnetic XP orbs + Mending repair, and Folia random-tick farming into `sky-server`, expanding automated tests to **`60/60`** passing (`0` warnings).

---

## [Phase 17 — Singleplayer Loopback (`--singleplayer-local`), World Seeds & Admin Commands] — 2026-12-09 (`d96ac7f`)
### Added
- Added `--singleplayer-local <port>` (strict `127.0.0.1` loopback bind, automatic first-player owner op grant, and graceful Anvil world save + shutdown when the local client disconnects), `--world <path>` world directory override, and `--seed <seed>` CLI override in `crates/sky-server/src/{main.rs,net.rs}`.
- Added `level-seed` support in `ServerProperties` (`parse_world_seed` supporting empty default, signed 64-bit integer seeds, and deterministic FNV-1a string hashing) and wired `LiveWorld::load_or_generate_with_config` so `PlayLoginS2c`, `RespawnS2c`, and `/seed` report the active world seed.
- Added `Difficulty` enum and `encode_change_difficulty` (`0x0A`) in `crates/sky-protocol/src/config_play.rs`, `difficulty` command spec in `crates/sky-command/src/lib.rs`, Peaceful-mode hostile mob strike suppression in `world_state.rs`, and full `/difficulty [peaceful|easy|normal|hard]`, `/seed`, `/gamemode <mode> [player]`, `/tp [player] <x y z | target>`, `/give [player] <item> [count]`, and `/kill [player]` support in `crates/sky-server/src/net.rs`.

---

## [Phase 16 — Server Sound Dispatch (`SOUND`/`SOUND_ENTITY`) & Profile Texture Forwarding] — 2026-12-07 (`b0b938b`..`55750a9`)
### Added
- Added `SoundSource` enum (`0..=10`: `Master`, `Music`, `Records`, `Weather`, `Blocks`, `Hostile`, `Neutral`, `Players`, `Ambient`, `Voice`, `Ui`) and bytecode-verified `encode_sound_entity` (`0x76`: `Holder<SoundEvent>` `registry_id + 1`, `SoundSource`, `entity_id`, `volume`, `pitch`, `seed`) alongside `encode_sound_effect` (`0x77`) and `textures` `ProfileProperty` round-trip tests in `crates/sky-protocol/src/{survival.rs,entities.rs}`.
- Added `crates/sky-server/src/sounds.rs` mapping block materials (`stone`, `grass`, `gravel`, `sand`, `snow`, `glass`, `wool`, `wood`, `metal`) to MC `26.3` `generated_sounds::id::*` events and dispatching `SOUND` / `SOUND_ENTITY` across block breaks/places, `1.8`-block stride ground footsteps (`ConnectedPlayer::step_distance`), melee/arrow/mob/zombie/fall/fluid hurt events, food eating, Chest open, Wooden/Iron Door toggle, Bow shoot, and Bucket fill/empty in `net.rs`, `tick.rs`, and `world_state.rs`, expanding automated tests to **`56/56`** passing (`0` warnings).

---

## [Phase 15 — Cellular Fluids (`0..7`), Buckets, Cobble/Stone/Obsidian, Drowning & Fire/Lava Damage] — 2026-12-07 (`fabb0ef`)
### Added
- Added `crates/sky-world/src/fluids.rs` implementing a deduplicated `FluidTickQueue` (`5`-tick Water, `30`-tick Overworld Lava, `30`-tick Fire), cellular flow (`level = 0..7` + falling `8`) with 4-block shortest-path `slope_distance` lookahead, infinite water source formation (`2+` horizontal sources over solid/source), lava+water reactions (`obsidian` on source, `cobblestone`/`stone` on flowing/falling), fragile block wash-away drops, limited fire spread & rain extinguishment, `resolve_bucket_interaction` (including `waterlogged` fill/empty), and `raycast_fluid_or_block` for server-side `USE_ITEM` bucket handling.
- Updated `sky-world/src/lighting.rs` (`lava` and `fire` block light `15`, `soul_fire` `10`, `lava` opacity `15`) and `sky-world/src/placement.rs` (`is_water_at` waterlogged support).
- Extended `sky-entity/src/vitals.rs` (`PlayerVitals::tick_fluids` for `300`-tick `air_supply`, armorless drowning, `4.0`-dmg lava & `1.0`-dmg fire burning, water/rain extinguishment) and `sky-protocol/src/entities.rs` (`encode_entity_metadata_full` syncing `0x01` `FLAG_ON_FIRE` + `DATA_AIR_SUPPLY_ID` index `1` + `DATA_POSE`).
- Wired `step_fluids`, `tick_fluids`, `bucket`/`water_bucket`/`lava_bucket`/`flint_and_steel` in `sky-server` (`world_state.rs`, `tick.rs`, `net.rs`), expanding automated tests to **`54/54`** passing (`0` warnings).

---

## [Phase 14 — Generated Block Property Schemas, Full Block-State Placement & Neighbor Connections] — 2026-12-06 (`e94c8e7`)
### Added
- Extended `tools/mc-codegen` and `crates/sky-world/src/generated_blocks.rs` with `117` deduplicated alphabetical mixed-radix `PROPERTY_SCHEMAS` verified across all `1,286` blocks (`35,723` states), plus zero-allocation `state_property`, `with_state_property`, `block_by_name`, and `parse_block_state_spec` (`block[prop=val,...]` support for `/setblock`).
- Added `crates/sky-world/src/placement.rs` implementing Vanilla `26.3` block-state placement & dynamic neighbor updates: Stairs (`facing`, `half`, `straight`/`inner_left`/`inner_right`/`outer_left`/`outer_right` corner resolution), Slabs (`bottom`/`top`/`double` merge + `2x` double-slab drops), Fences/Walls/Glass Panes & Iron Bars horizontal/vertical neighbor connections, 2-block Doors (`hinge` + paired upper/lower toggle & break), 2-block Beds (`foot`/`head` + paired break), Trapdoors & Fence Gates, standing & `wall_torch`es, hanging/standing Lanterns, Log/Pillar `axis` (`x`/`y`/`z`), and `waterlogged=true` placement in water.
- Wired paired Double Chests (`type=left`/`right` -> `54`-slot `MenuKind::DoubleChest` container window) in `sky-server/src/world_state.rs`, upgraded `sky-world/src/lighting.rs` (`wall_torch` `14`, `lantern` `15`, `soul_torch`/`soul_lantern` `10` emission + non-cube `0` light opacity) and synchronized chunk `biome_id`s (`41` Plains, `22` Forest, `15` Desert, `49` Snowy Taiga, `52` Stony Peaks), expanding automated tests to **`47/47`** passing (`0` warnings).

---

## [Phase 13 — Runtime Data-Pack Loader, EULA Gate & Recipe Book Protocol] — 2026-12-02 (`05f5c65`)
### Added
- Added `crates/sky-inventory/src/datapack.rs` (`RuntimeDataPack`, `RuntimeRecipe`, `BlockLootTable`, plus minimal bounds-checked `.jar`/`.zip` reader via `flate2`) loading Vanilla `data/minecraft/{tags/item,recipe,loot_table/blocks}` at runtime from the server admin's local official data (zero Mojang assets in Git), with built-in fallback for standalone tests.
- Added `eula.txt` `eula=true` enforcement (`ensure_eula_accepted` in `sky-server/src/config.rs`) and `--vanilla-data` / `SOLARA_VANILLA_DATA` / `vanilla_data_path` startup loading in `sky-server/src/main.rs` (verified loading `1,669` recipes, `1,187` block loot tables, and `236` item tags at runtime).
- Added MC `26.3` (`777`) Recipe Book codecs in `crates/sky-protocol/src/survival.rs`: `s2c::RECIPE_BOOK_SETTINGS` (`0x4D`), `RECIPE_BOOK_ADD` (`0x4B`), `RECIPE_BOOK_REMOVE` (`0x4C`), `PLACE_GHOST_RECIPE` (`0x40`), `c2s::PLACE_RECIPE` (`0x27`), `RECIPE_BOOK_CHANGE_SETTINGS` (`0x2F`), and `RECIPE_BOOK_SEEN_RECIPE` (`0x30`).
- Wired `apply_place_recipe` auto-fill, datapack furnace smelting (`tick_smelt_with_resolver`), and datapack block loot evaluation in `sky-server`, expanding automated tests to **`43/43`** passing (`0` warnings).

---

## [Phase 12 — Full Vanilla Container/Window Protocol & GUIs] — 2026-12-02 (`ee2e4bb`)
### Added
- Added `crates/sky-inventory/src/container.rs` (`MenuKind`, `ClickMode`, `match_crafting_grid` `2x2`/`3x3` shaped & shapeless matching, and `WindowSlotView::apply_click` supporting `PICKUP`, `QUICK_MOVE`, `SWAP`, `CLONE`, `THROW`, `QUICK_CRAFT`, and `PICKUP_ALL`).
- Added MC `26.3` (`777`) container wire codecs in `crates/sky-protocol/src/survival.rs`: `s2c::OPEN_SCREEN` (`0x3C`), `s2c::CONTAINER_SET_CONTENT` (`0x12`), `s2c::CONTAINER_SET_SLOT` (`0x14`), `s2c::CONTAINER_SET_DATA` (`0x13`), `s2c::CONTAINER_CLOSE` (`0x11`), `c2s::CONTAINER_CLICK` (`0x12`), and `c2s::CONTAINER_CLOSE` (`0x13`), plus `HashedStack` / `OPTIONAL_STREAM_CODEC` helpers and round-trip tests.
- Added `OpenContainerState`, `FurnaceSyncUpdate`, `open_container_window`, `apply_player_container_click`, and `close_player_container` in `sky-server` (`world_state.rs`, `tick.rs`, `net.rs`), opening interactive windows on `crafting_table`, `chest` (and adjacent double chest), `furnace`, `smoker`, and `blast_furnace` while streaming live furnace burn/cook progress (`CONTAINER_SET_DATA`).
- Added `burn_max_ticks: u16` tracking in `sky-block-entity/src/furnace.rs` and expanded automated tests to **`42/42`** passing (`0` warnings).

---

## [Phase 11 — Block Hardness, Tool Tiers, Crack Stages, Durability & Sneak/Sprint Sync] — 2026-12-02 (`b3ff428`)
### Added
- Added `crates/sky-world/src/mining.rs` with MC `26.3` block hardness, `VANILLA_NETWORK_TAGS`-backed `mineable/*` + `needs_*_tool` harvest gating (`diamond_ore` requires Iron+ pickaxe; `bedrock` unbreakable), per-tick speed math, and `0..=9` crack-stage calculation.
- Added server-side `ActiveMining` progress tracking in `sky-server` (`world_state.rs`, `tick.rs`, `net.rs`), broadcasting `s2c::BLOCK_DESTRUCTION` (`0x05`) crack stages to nearby players and rejecting impossibly fast Survival breaks.
- Added `damage: u16` durability tracking on `ItemStack` (`sky-inventory`), wear on block break / melee / bow / shield / armor hits, and `minecraft:damage` (`id = 3`) component patching in `s2c::SET_PLAYER_INVENTORY` (`0x6E`).
- Added `c2s::PLAYER_INPUT` (`0x2B`) sneak/sprint decoding, `s2c::SET_ENTITY_DATA` (`0x65`) crouch/sprint pose & shared flag broadcasts, and Vanilla sprint hunger exhaustion (`PlayerVitals::add_exhaustion`).
- Expanded test suite to **`41/41`** passing tests (`0` warnings).

---

## [Unreleased — 45-Phase Playable-First Master Plan] — 2026-11-29
### Changed
- Re-planned the roadmap from `Phase 0–30` to `Phase 0–45`, grouped into `7` stages (`Stage 0`–`Stage 6`). Stage 1 (`Phases 11–18`) now targets a fully playable survival server first.
- Rewrote `PHASES.md` and `ROADMAP.md`; updated `README.md`, `FEATURES.md`, `TESTING.md`; added ADR-007 to ADR-009 in `DECISIONS.md`.
- Documentation only — no source code changes.

---

## [Unreleased — Phase 10 Baseline + Full Documentation Suite] — 2026-11-28
### Added
- Added complete public documentation suite (`ARCHITECTURE.md`, `DECISIONS.md`, `FEATURES.md`, `PHASES.md`, `ROADMAP.md`, `SECURITY.md`, `BRANDING.md`, `CHANGELOG.md`, `TESTING.md`) and updated `README.md` doc links.

---

## [Phase 10 — Potion Effects, Golden Apples, Beds, Shields & Dynamic Torch Light] — 2026-11-28 (`ea7e990`)
### Added
- Created crate #13 `crates/sky-effects` (`src/lib.rs`) implementing server-ticked `Speed`, `Strength`, `Regeneration`, `Resistance`, and `Night Vision` buffs + Golden Apple (`REGENERATION II` + `RESISTANCE`).
- Added bytecode-verified `s2c::UPDATE_MOB_EFFECT` (`0x87`) and `s2c::REMOVE_MOB_EFFECT` (`0x4F`) codecs in `crates/sky-protocol/src/survival.rs` plus `/effect` command.
- Added `minecraft:red_bed` right-click personal respawn point saving + night-skip (`>= 12,500` ticks -> `1,000` morning ticks).
- Added `minecraft:shield` `50%` melee/mob damage mitigation, Furnace `raw_gold -> gold_ingot` smelting, `30` total Survival crafting recipes (`gold_ingot`, `golden_apple`, `shield`, `red_bed`, `diamond_helmet`), and dynamic `torch` (`14`) & `glowstone` (`15`) chunk re-lighting (`LiveWorld::reencode_chunk_packet`).
- Expanded test suite to **`39/39`** passing tests; verified green on Linux & Windows CI (`Run 46102701893`).

---

## [Phase 9 — 3D Bow/Arrow Projectiles, Wearable Armor, XP Levels & Doors/Ladders] — 2026-11-28 (`c06ee26`)
### Added
- Created crate #12 `crates/sky-projectile` (`src/lib.rs`) with ballistic `WorldArrow` flight, swept-AABB mob/PvP hit detection, knockback, and shooter XP rewards.
- Added Leather, Iron, and Diamond armor equipping (`USE_ITEM` -> slots `36..=39`) and up to `80%` damage reduction.
- Added bytecode-verified MC `26.3` `s2c::SET_EXPERIENCE` (`0x69`) XP progression, `/xp`, `25` crafting recipes, right-click `oak_door` open/close toggling (`7254 <-> 7252`), and `ladder` fall-distance reset (`38/38` tests).

---

## [Phase 8 — 5 Biomes, Structures, Chest & Furnace Block Entities, 8 Mobs & Weather] — 2026-11-28 (`57118e2`)
### Added
- Created crate #11 `crates/sky-block-entity` (`ChestBlockEntity` `27`-slot storage + Folia-ticked `FurnaceBlockEntity` smelting).
- Expanded `sky-world` to `5` biomes (`Plains`, `Forest`, `Desert`, `SnowyTaiga`, `RockyPeaks`) with Birch/Spruce trees, Cacti, Snow/Ice lakes, Desert Wells, and Cobblestone Watchtower Ruins.
- Expanded `sky-entity` to `8` Overworld mobs (`Pig`, `Cow`, `Sheep`, `Chicken`, `Zombie`, `Skeleton`, `Spider`, `Creeper`), added `/weather`, and added `LEVEL_EVENT(2001)` block-break particle broadcasts (`37/37` tests).

---

## [Phase 7 — Playable Survival Loop, Ores, Drops/Pickup, 16 Recipes, WorldClock & Lua] — 2026-11-27 (`9e683d7`)
### Added
- Created crate #10 `crates/sky-scripting` loading `plugins/*.lua` scripts (`welcome.lua`).
- Added underground Coal, Iron, Gold & Diamond ore veins, `WorldItemDrop` entities + `20 TPS` auto-pickup (`TAKE_ITEM_ENTITY` `0x7F` + `SET_PLAYER_INVENTORY` `0x6E`), `16` crafting recipes, food consumption, Zombie melee attacks, and MC `26.3` `WorldClock` (`SET_TIME` `0x73` + `/time`) (`36/36` tests).

---

## [Phase 6 — Modular Multi-Crate Workspace, Generated Registries, Combat & Mob AI] — 2026-11-26 (`b1e4cd0`)
### Added
- Split server into modular crates (`sky-data`, `sky-inventory`, `sky-entity`, `sky-command`, `sky-api`), generated `1,658` items / `161` entities / `1,991` sounds / `128` particles / `40` mob effects, and implemented `PlayerVitals`, `c2s::ATTACK` PvP/PvE combat, `PERFORM_RESPAWN`, and initial Overworld Mob AI (`35/35` tests).

---

## [Phases 0–5 — Protocol `777`, Auth/Proxy, Worldgen, Lighting, Anvil & Folia Ticker] — 2026-11-25 (`cd98fc0` → `c25fc97`)
### Added
- Initialized standalone `Solara-Sky` Cargo workspace, MC `26.3` (`777`) Handshake/Status/Login/Configuration/Play state machine, RSA-1024 + `AES-128-CFB8` online auth, Velocity `HMAC-SHA256` & BungeeCord forwarding, `32` registries & `773` tags, `rayon` Overworld generator (`741 chunks/sec`), `24`-section Sky/Block BFS lighting, async Anvil `.mca` saving, Folia region ticker, `/tps` profiler, `sky-api` plugins, JSON ACL, and Linux/Windows GitHub Actions CI.

---

> **NOT AN OFFICIAL MINECRAFT PRODUCT. NOT APPROVED BY OR ASSOCIATED WITH MOJANG OR MICROSOFT.**
