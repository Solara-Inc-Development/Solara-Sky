# ROADMAP.md — Solara-Sky Long-Term Roadmap

`Solara-Sky` is engineered in four major stages to deliver **100% Vanilla Minecraft: Java Edition `26.3` gameplay parity** with native Rust multi-core performance.

---

## Completed Foundation (`Phases 0–10`) — DONE
- Full MC `26.3` (`777`) network protocol, Online/Offline auth, Velocity & BungeeCord proxy support, `32` registries & `773` tags.
- `13` modular crates, multi-core `5`-biome Overworld terrain + caves + ores + structures, `24`-section Sky/Block lighting + dynamic Torch/Glowstone re-lighting, and async Anvil `.mca` saving.
- Playable Survival loop: health/hunger/fall damage, PvE/PvP combat, Armor & Shield mitigation, `3D` Bow/Arrows, `8` mobs, `27`-slot Chests, smelting Furnaces, item drops/pickup, `30` recipes, XP levels, Potion Effects, Golden Apples, Doors/Ladders, Red Beds, Day/Night `WorldClock`, Weather, `sky-api` + `.lua` plugins, and JSON ACL.

---

## Stage 1: Core Survival Fidelity, Real Window GUIs & Fluids (`Phases 11–15`)
- Server-validated block hardness, tool harvest tiers, block-crack animations, item durability, and sneak (`Shift`) pose sync.
- Full Vanilla container window packets (`3x3` Crafting Table, Chest/Double Chest, Furnace/Smoker/Blast Furnace, Shulker Box).
- Full directional block-state placement (stairs, slabs, fences, walls, trapdoors, signs), dynamic water/lava flow (`0..7`) + buckets, and Enchanting Table + Anvil + Grindstone mechanics.

## Stage 2: Redstone Automation, All Recipes, Farming, Vehicles & Brewing (`Phases 16–21`)
- Complete `0..15` Redstone signal engine, Repeaters, Comparators, Pistons/Sticky Pistons (`12`-block Slime/Honey push solver), Hoppers, Dispensers, Observers, and TNT explosions.
- Data-driven `1,200+` JSON recipe loader (including Stonecutter, Netherite Smithing, and Armor Trims).
- Farming/crops, animal breeding/taming, fishing, Boats, Minecarts/Rails, Horses/Mounts, Elytra + Firework flight, and Brewing Stand (`40` potion effects).

## Stage 3: Dimensions, Bosses, Full Worldgen & Structures (`Phases 22–26`)
- **The Nether** (`1:8` portals, 5 biomes, Fortresses, Bastions, Piglin bartering, Blazes, Ghasts, **Wither Boss**, Beacons).
- **The End** (Strongholds, **Ender Dragon** boss fight, Outer End Islands, End Cities/Ships, Shulkers, Ender Chests).
- All `50+` Overworld surface & 3D cave biomes (`Lush`, `Dripstone`, `Deep Dark`), Villages + `15` Villager trading professions + Raids, Ocean Monuments, Woodland Mansions, Ancient Cities (**Warden**), and Trial Chambers (**`Mace`** & `Breeze`).

## Stage 4: Complete Vanilla Systems & Extreme Rust Optimization (`Phases 27–30`)
- Full `161`-entity equipment/metadata sync, `1,991` sound broadcasts, Advancements, Statistics, Scoreboards/Teams, Bossbars, JSON Loot Tables, and full Brigadier commands (`/execute`, `/fill`, `/clone`, `/gamerule`).
- Lock-free Folia region queues, SIMD worldgen/lighting kernels, zero-allocation packet framing, and high-concurrency stress benchmarks.

---

> **NOT AN OFFICIAL MINECRAFT PRODUCT. NOT APPROVED BY OR ASSOCIATED WITH MOJANG OR MICROSOFT.**
