# PHASES.md — Solara-Sky Development Phases (`Phase 0` – `Phase 45`)

> **Overall Progress:** `21 / 46` Phases (`Stage 0`, `Stage 1`, and `Phases 19–20` Complete; `Phases 21–45` Planned)  
> **Structure:** `7` Stages (`Stage 0` – `Stage 6`) — **Playable-First**: Stage 1 delivers a fully playable survival game before later stages add more content.  
> **Target:** Complete, optimized Vanilla Minecraft: Java Edition `26.3` (`777`) server

---

## Stage 0 — Core Engine & Survival Foundation (`Phases 0–10`) — COMPLETE

| Phase | Title | Status | Commit / Notes |
| :--- | :--- | :--- | :--- |
| **Phase 0** | Workspace Bootstrap, Codegen (`tools/mc-codegen`) & CI Matrix | **Completed** | `cd98fc0` |
| **Phase 1** | Handshake, Status Ping, Online/Offline Login, RSA/AES & Velocity/Bungee Forwarding | **Completed** | `cd98fc0` |
| **Phase 2** | MC `26.3` Configuration State (`32` Registries, `773` Tags) & Initial Play Chunk Stream | **Completed** | `c9078fe` |
| **Phase 3** | Anvil `.mca` Region Persistence, Live Block Updates, Chat & Admin Commands | **Completed** | `e52f0b1` |
| **Phase 4** | Multi-Core `rayon` Terrain & Caves, 24-Section Sky/Block Lighting & Multiplayer Entities | **Completed** | `f5bbff2` |
| **Phase 5** | Folia-Style Region Ticking, `/tps` MSPT Profiler, `sky-api` Plugins & JSON ACL | **Completed** | `c25fc97` |
| **Phase 6** | Modular Multi-Crate Split, Generated `26.3` Registries, Survival Vitals, PvP/PvE & Mob AI | **Completed** | `b1e4cd0` |
| **Phase 7** | Ores, Item Drops/Pickup, `16` Recipes, Food, `26.3` `WorldClock` Time & `.lua` Scripting | **Completed** | `9e683d7` |
| **Phase 8** | `5` Biomes, Structures, Chest & Furnace Block Entities, `8` Mobs & Weather | **Completed** | `57118e2` |
| **Phase 9** | `3D` Bow/Arrow Projectiles, Wearable Armor Defense, XP Levels, Doors/Ladders & `25` Recipes | **Completed** | `c06ee26` |
| **Phase 10** | Status Potion Effects, Golden Apples, Beds & Night-Skip, Shields, `30` Recipes & Torch Light | **Completed** | `ea7e990` |

## Stage 1 — Fully Playable Survival Game (`Phases 11–18`) — COMPLETE

| Phase | Title | Status |
| :--- | :--- | :--- |
| **Phase 11** | Block Hardness, Harvest Tool Tiers, Crack Stages, Item Durability & Sneak/Sprint Sync | **Completed** (`b3ff428`) |
| **Phase 12** | Full Vanilla Container/Window Protocol (`3x3` Crafting Table, Chest/Double Chest, Furnace/Smoker/Blast Furnace) | **Completed** (`ee2e4bb`) |
| **Phase 13** | Runtime Data-Pack Loader — All `1,200+` Vanilla Recipes & Block Loot Tables (read from the admin's local official data; zero Mojang files in Git) | **Completed** (`05f5c65`) |
| **Phase 14** | Full Block-State Placement (Stairs, Slabs, Fences, Walls, Doors, Trapdoors, Torches, Lanterns, Log Axis) | **Completed** (`e94c8e7`) |
| **Phase 15** | Water & Lava Cellular Flow (`0..7`), Buckets, Cobble/Stone/Obsidian Generation, Drowning & Fire/Lava Damage | **Completed** (`fabb0ef`) |
| **Phase 16** | Server Sound Event Dispatch (`SOUND` / `SOUND_ENTITY`) & Mojang Skin/Cape Profile Forwarding | **Completed** (`55750a9`) |
| **Phase 17** | Singleplayer Loopback Mode (local launch by a client), World Seeds & Core Admin Commands (`/seed`, `/gamemode`, `/tp`, `/give`, `/kill`, `/difficulty`) | **Completed** (`d96ac7f`) |
| **Phase 18** | Enchanting Table, Anvil, Grindstone, Core Enchantments, XP Orbs, Crops, Bone Meal, Animal Breeding & Shears | **Completed** (`e4d392e`) |

## Stage 2 — Beat-the-Game Progression: Nether, End, Bosses & Mobility (`Phases 19–25`) — IN PROGRESS

| Phase | Title | Status |
| :--- | :--- | :--- |
| **Phase 19** | Brewing Stand, All `40` Vanilla Effects, Splash/Lingering Potions & Tipped Arrows | **Completed** (`1d40cb5`) |
| **Phase 20** | Boats, Minecarts & Rails, Horses/Donkeys/Mules, Leads & Fishing | **Completed** (2026-12-15) |
| **Phase 21** | The Nether Dimension (`1:8` Portals, `5` Biomes, Fortresses, Bastions, Respawn Anchor) | Planned (next, on approval) |
| **Phase 22** | Nether Mobs, Piglin Bartering, Smithing (Netherite + Armor Trims), **Wither Boss** & Beacons | Planned |
| **Phase 23** | Strongholds, Eyes of Ender, The End & **Ender Dragon** Boss Fight | Planned |
| **Phase 24** | Outer End Islands, End Cities/Ships, Shulkers, Ender Chests/Pearls & **Elytra + Firework** Flight | Planned |
| **Phase 25** | Advancements, Player Statistics, Hardcore & Spectator Modes | Planned |

## Stage 3 — Redstone Engineering, Automation & Explosions (`Phases 26–29`)

| Phase | Title | Status |
| :--- | :--- | :--- |
| **Phase 26** | Redstone Signal Graph (`0..15`): Dust, Torches, Repeaters, Comparators, Switches, Plates, Lamps & Iron Doors | Planned |
| **Phase 27** | Pistons & Sticky Pistons (`12`-Block Push Solver + Slime/Honey) | Planned |
| **Phase 28** | Hoppers, Droppers, Dispensers, Crafter, Observers, Note Blocks & Jukeboxes | Planned |
| **Phase 29** | Explosion Engine (TNT, Creeper, Bed, End Crystal), Falling Blocks & Armor Stands | Planned |

## Stage 4 — Full World: Biomes, Villages, Raids & Structures (`Phases 30–36`)

| Phase | Title | Status |
| :--- | :--- | :--- |
| **Phase 30** | All `50+` Overworld Surface & 3D Cave Biomes (Multi-Noise Biome Router) | Planned |
| **Phase 31** | Dungeons/Spawners, Mineshafts, Geodes, Desert & Jungle Temples, Igloos, Witch Huts & Ruined Portals | Planned |
| **Phase 32** | Jigsaw Villages, `15` Villager Professions & Trading, Wandering Trader & Iron Golems | Planned |
| **Phase 33** | Pillager Outposts, Illagers, Multi-Wave Raids, Totem of Undying & Hero of the Village | Planned |
| **Phase 34** | Oceans, Shipwrecks, Treasure Maps, Conduits, Tridents & Ocean Monuments | Planned |
| **Phase 35** | Woodland Mansions, Ancient Cities, Sculk Vibration System & **Warden** | Planned |
| **Phase 36** | Trial Chambers, Trial Spawners, Vaults, Breeze, Bogged, Wind Charges, **Mace** & `26.3` Additions | Planned |

## Stage 5 — Complete Content, Creative, Commands & Plugins (`Phases 37–42`)

| Phase | Title | Status |
| :--- | :--- | :--- |
| **Phase 37** | All `161/161` Entities (remaining passive, neutral, pet & `26.3` mobs) | Planned |
| **Phase 38** | All Utility Blocks & Items (Signs, Books/Lecterns, Banners/Loom, Stonecutter, Maps, Campfires, Candles, Copper, Bundles) | Planned |
| **Phase 39** | Creative Mode Validation, Pick-Block, Structure Blocks & Command Blocks | Planned |
| **Phase 40** | Full Brigadier Command Tree (`/execute`, `/fill`, `/clone`, `/gamerule`, ...), Scoreboards, Teams, Bossbars & World Border | Planned |
| **Phase 41** | Custom DataPacks + `/reload` (recipes, tags, loot tables, dimensions, functions) | Planned |
| **Phase 42** | Pure-Rust Plugin SDK (`sky-api` v2 + sandboxed pure-Rust WASM), Permissions & Multi-World | Planned |

## Stage 6 — Extreme Optimization & Release Hardening (`Phases 43–45`)

| Phase | Title | Status |
| :--- | :--- | :--- |
| **Phase 43** | Extreme Server Optimization (SIMD worldgen/lighting, lock-free Folia queues, zero-alloc packets, `1,000+` bot stress suite) | Planned |
| **Phase 44** | Dynamic View-Distance Streaming, Priority Chunk Queues & Network Packet Batching | Planned |
| **Phase 45** | Vanilla Differential Parity Testing, Security Fuzzing & Production Release Hardening | Planned |

---

> **NOT AN OFFICIAL MINECRAFT PRODUCT. NOT APPROVED BY OR ASSOCIATED WITH MOJANG OR MICROSOFT.**
