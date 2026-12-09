# FEATURES.md — Solara-Sky Feature Matrix

> **Target Minecraft Version:** Java Edition **`26.3`** (*Wilderness Bound*, Protocol **`777`**)  
> **Current Baseline:** `Phase 17 Complete`

---

## 1. Implemented & Verified Features (`Phases 0–17`)

### Networking, Auth & Proxy Support
- [x] Server List Ping (`Status` JSON + latency `Ping`/`Pong` + plugin MOTD hook)
- [x] `online-mode=true` (`RSA-1024`, Mojang `sessionserver` `hasJoined`, `AES-128-CFB8` stream cipher)
- [x] `online-mode=false` (Vanilla-compatible `OfflinePlayer:<name>` UUIDv3)
- [x] **Velocity modern forwarding** (`velocity:player_info` v1–v4 `HMAC-SHA256` signature check)
- [x] **BungeeCord IP forwarding** (`Handshake` address payload decoding)
- [x] Zlib packet compression, max frame bounds, and per-second packet rate limiting
- [x] Full `Configuration` state (`minecraft:core` `26.3` known packs, `32` registries, `773` tags)

### World Generation, Lighting & Persistence
- [x] `24`-section bit-packed `PalettedBlocks` chunk storage (`Y = -64..319`)
- [x] Multi-core `rayon` Overworld generator (`~741 chunks/sec`) with caves and Coal, Iron, Gold, Redstone & Diamond ores
- [x] `5` Overworld biomes (`Plains`, `Forest`, `Desert`, `Snowy Taiga`, `Rocky Peaks`)
- [x] Natural Oak/Birch/Spruce trees, Cacti, Snow/Ice basins, Desert Wells & Cobblestone Watchtower Ruins
- [x] `24`-section Sky Light & Block Light BFS propagation + live `torch` (`14`) & `glowstone` (`15`) chunk re-lighting
- [x] Async Anvil `.mca` region loading and atomic saving (`/save` + dirty chunk tracking)

### Survival Gameplay, Combat, Entities & Containers
- [x] Survival `PlayerVitals` (health, food, saturation, natural regen, fall damage, death & respawn)
- [x] Melee PvE & PvP combat (`c2s::ATTACK`) with weapon damage tiers, knockback & hurt animations
- [x] Wearable Leather, Iron & Diamond armor (`up to 80%` damage reduction) + `shield` (`50%` damage block)
- [x] `3D` Bow & Arrow ballistic projectiles (`sky-projectile`) with swept-AABB mob/PvP hits
- [x] `8` Overworld AI mobs (`Pig`, `Cow`, `Sheep`, `Chicken`, `Zombie`, `Skeleton`, `Spider`, `Creeper`)
- [x] Floating `WorldItemDrop` entities on block break / mob death + `20 TPS` nearby auto-pickup
- [x] Persistent `27`-slot `Chest` & ticking `Furnace` (`raw_iron`, `raw_gold`, `sand`, `cobblestone`, `beef`, `porkchop`)
- [x] `30` Survival crafting recipes (`/craft`, `/recipes`), XP levels (`SET_EXPERIENCE`, `/xp`), Status Potion Effects (`Speed`, `Strength`, `Regeneration`, `Resistance`, `Night Vision`), and Golden Apples
- [x] Interactive `oak_door` toggling, `ladder` fall-reset, `red_bed` personal respawn & night-skip, `26.3` `WorldClock` (`/time`), and Rain (`/weather`)
- [x] **Phase 11 Survival Mechanics:** Data-driven block hardness & harvest tool tiers (`VANILLA_NETWORK_TAGS`), `s2c::BLOCK_DESTRUCTION` (`0x05`) crack stages (`0..=9`), anti-fast-break validation, `ItemStack::damage` durability wear synced via `minecraft:damage` (`id = 3`), and `c2s::PLAYER_INPUT` (`0x2B`) sneak/sprint pose & hunger exhaustion sync
- [x] **Phase 12 Container Windows & GUIs:** Full MC `26.3` container window protocol (`s2c::OPEN_SCREEN` `0x3C`, `CONTAINER_SET_CONTENT` `0x12`, `CONTAINER_SET_SLOT` `0x14`, `CONTAINER_SET_DATA` `0x13`, `CONTAINER_CLOSE` `0x11`, `c2s::CONTAINER_CLICK` `0x12`, `c2s::CONTAINER_CLOSE` `0x13`), supporting `3x3` Crafting Table, `27`-slot Chest / `54`-slot Double Chest, Furnace / Smoker / Blast Furnace with live burn/cook progress streaming, and server-authoritative `PICKUP`, `QUICK_MOVE`, `SWAP`, `CLONE`, `THROW`, `QUICK_CRAFT` drag-split, and `PICKUP_ALL` click handling
- [x] **Phase 13 Runtime Data-Pack Loader & Recipe Book:** Enforces `eula=true` (`eula.txt`); loads `data/minecraft/{tags/item,recipe,loot_table/blocks}` at runtime from the server admin's local official data folder or `.jar`/`.zip` (`--vanilla-data` / `SOLARA_VANILLA_DATA` / `vanilla_data_path`, zero Mojang files in Git), loading `1,669+` shaped/shapeless/smelting/blasting/smoking/campfire/stonecutting recipes, `236+` recursive item tags, and `1,187+` block loot tables with tool/silk-touch/fortune conditions, plus `s2c::RECIPE_BOOK_SETTINGS` (`0x4D`), `RECIPE_BOOK_ADD` (`0x4B`), `RECIPE_BOOK_REMOVE` (`0x4C`), `PLACE_GHOST_RECIPE` (`0x40`), and `c2s::PLACE_RECIPE` (`0x27`) grid auto-fill
- [x] **Phase 14 Full Block-State Placement & Neighbor Connections:** Generated `117` alphabetical mixed-radix `PROPERTY_SCHEMAS` across all `1,286` blocks (`35,723` states) + `/setblock <x> <y> <z> block[prop=val,...]`; server-side `resolve_block_placement` for Stairs (`facing`, `half`, `straight`/`inner_*`/`outer_*` corner snapping), Slabs (`bottom`/`top`/`double` merging + `2x` drops), Fences/Walls/Glass Panes & Iron Bars dynamic neighbor connections, 2-block Doors (`hinge` + paired toggle/break), 2-block Beds (paired place/break + sleep), Trapdoors & Fence Gates, standing & `wall_torch`es (`14` light), hanging/standing Lanterns (`15` light), Log/Pillar `axis` (`x`/`y`/`z`), `waterlogged=true` placement in water, and paired `54`-slot Double Chests (`MenuKind::DoubleChest`)
- [x] **Phase 15 Fluids, Buckets, Drowning & Fire/Lava Damage:** Deduplicated `FluidTickQueue` driving cellular Water (`5`-tick) and Lava (`30`-tick) flow (`0..7` + falling `8`) with 4-block shortest-path `slope_distance` lookahead, infinite water source formation, lava+water -> `cobblestone`/`stone`/`obsidian` generation, fragile block wash-away, fire spread & rain extinguishment, `bucket`/`water_bucket`/`lava_bucket`/`flint_and_steel` in `USE_ITEM_ON` & `USE_ITEM` (plus `waterlogged` fill/empty & water retention on break), emissive `lava`/`fire` (`15`) & `soul_fire` (`10`) block light, underwater `air_supply` (`300` ticks) + armorless drowning, lava/fire burning & water extinguishment synced via `SET_ENTITY_DATA` (`0x65`)
- [x] **Phase 16 Server Sound Dispatch & Skin Profile Forwarding:** Bytecode-verified MC `26.3` `SoundSource` (`0..=10`), `s2c::SOUND` (`0x77`), and `s2c::SOUND_ENTITY` (`0x76`) (`Holder<SoundEvent>` registry IDs from `sky_data::generated_sounds`) dispatched across material-grouped block breaks/places (`stone`, `grass`, `gravel`, `sand`, `snow`, `glass`, `wool`, `wood`, `metal`), `1.8`-block stride ground footsteps, melee/arrow/zombie/fall/fluid hurt sounds, food eating, Chest open, Wooden/Iron Door toggle, Bow shooting, and Bucket fill/empty, alongside Mojang `textures` profile property forwarding in `PLAYER_INFO_UPDATE` (`0x47`)
- [x] **Phase 17 Singleplayer Loopback, World Seeds & Core Admin Commands:** `--singleplayer-local <port>` (`127.0.0.1` bind, owner auto-op, graceful Anvil save & shutdown on client exit), `--world <path>`, `--seed <seed>`, `level-seed` in `server.properties`, `Difficulty` (`CHANGE_DIFFICULTY` `0x0A` + Peaceful hostile mob suppression), and `/seed`, `/difficulty`, `/gamemode`, `/tp`, `/give`, `/kill` targeting support

### Server Administration & Plugins
- [x] Folia-style regionized tick scheduler + `/tps` (`5s`/`1m` TPS & avg/`p95` MSPT profiler)
- [x] Native Rust `sky-api` (`SkyPlugin`) + `.lua` script plugins (`plugins/*.lua`)
- [x] JSON ACL (`ops.json`, `whitelist.json`, `banned-players.json`) & `Tab` command auto-completion

---

## 2. Partially Implemented Mechanics (Scoped for Upcoming Phases)

- **Ambient Music / Disc / Dimension Sounds:** Core gameplay `SOUND` / `SOUND_ENTITY` triggers are dispatched; weather thunder, jukebox records, and Nether/End ambience are tracked in later stages (`Phases 17–24`).

---

## 3. Planned Features (`Phases 17–45`)

See [PHASES.md](./PHASES.md) and [ROADMAP.md](./ROADMAP.md) for the complete `35`-phase, 6-stage plan. **Stage 1 (`Phases 11–18`)** makes the server fully playable first (mining/durability, real container windows, all Vanilla recipes, block shapes, fluids, sounds, singleplayer loopback, enchanting & farming). Later stages cover Enchanting/Anvils, full Redstone + Pistons/Hoppers/TNT, Farming/Breeding/Fishing, Boats/Minecarts/Mounts/Elytra, Brewing (`40` effects), The Nether + Wither, The End + Ender Dragon, all `50+` Overworld/Cave biomes, Villages/Trading/Raids, Monuments/Ancient Cities (`Warden`)/Trial Chambers (`Mace`), Advancements/Scoreboards/Loot Tables, and extreme SIMD/Folia optimization.

---

> **NOT AN OFFICIAL MINECRAFT PRODUCT. NOT APPROVED BY OR ASSOCIATED WITH MOJANG OR MICROSOFT.**
