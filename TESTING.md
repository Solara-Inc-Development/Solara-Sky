# TESTING.md — Solara-Sky Build, Test & Validation Guide

---

## 1. Exact Build, Lint & Test Commands

Run all three mandatory quality gates from the repository root (`solara-sky/`):

```bash
# 1. Strict Rustfmt formatting verification
cargo fmt --all -- --check

# 2. Workspace-wide Clippy static analysis (zero warnings permitted)
cargo clippy --workspace --all-targets -- -D warnings

# 3. Full unit & cross-crate integration test suite
cargo test --workspace

# 4. Build optimized release server binary
cargo build --release --bin solara-sky
```

---

## 2. Current Automated Test Results (`Phase 20` — Stage 2)

**Total Passing Tests:** **`67 / 67`** (`0` failures, `0` warnings on `rustc 1.100.0`, `cargo fmt --all -- --check` + `cargo clippy --workspace --all-targets -- -D warnings` + `cargo test --workspace`)

| Crate / Target | Tests | Validated Subsystems |
| :--- | :---: | :--- |
| `mc-codegen` | `2` | Generated MC `26.3` packet IDs, registries, and network tags |
| `sky-data` | `1` | Generated MC `26.3` (`777`) item, entity, sound, particle & mob effect lookups |
| `sky-protocol` | `20` | `VarInt`/`VarLong`, network NBT, zlib frame bounds, `AES-128-CFB8` stream crypto, offline UUIDv3, `LoginFinished` `26.3` `session_id`, BungeeCord & Velocity `HMAC-SHA256` forwarding, `PlayLogin` `26.3`, `Difficulty`/`CHANGE_DIFFICULTY`, survival/inventory/`WorldClock`/suggestion codecs, `BLOCK_DESTRUCTION`, `PLAYER_INPUT`, `SET_ENTITY_DATA` (`DATA_BABY_ID`/`DATA_WOOL_ID`/`DATA_VALUE`/cloud/tipped arrow/potion/boat/fishing hook/horse metadata), `OPEN_SCREEN`/`MOUNT_SCREEN_OPEN`/`CONTAINER_*`, `CONTAINER_BUTTON_CLICK`, `RENAME_ITEM`, `INTERACT`, `ENTITY_EVENT`, `SET_PASSENGERS`, `SET_ENTITY_LINK`, `SET_EQUIPMENT`, `MOVE_VEHICLE`, `PADDLE_BOAT`, `PLAYER_COMMAND`, full `DATA_COMPONENT_TYPE` item wire sync (incl. `potion_contents=53`), `SOUND`/`SOUND_ENTITY`, and `PLAYER_INFO_UPDATE` `textures` properties |
| `sky-world` | `17` | `PalettedBlocks` bit-storage promotion, `5`-biome terrain & structure generation, `24`-section Sky/Block BFS lighting (`torch`/`wall_torch` `14`, `glowstone`/`lantern`/`lava`/`fire` `15`), Anvil `.mca` round-trip persistence, `mining` hardness/harvest/Efficiency/crack-stage math, `placement` stairs/double-slabs/fences/walls/2-block doors/beds/wall-torches/lanterns/logs/double-chests/anvils/grindstones & rails (`rail`/`powered_rail`/`detector_rail`/`activator_rail`), `fluids` cellular flow/slope lookahead/infinite water/obsidian-cobble reactions/buckets, and `farming` hoe tilling/hydration/crops/Bone Meal/Fortune |
| `sky-inventory` | `6` | Stack merging (incl. `tipped_arrow`), tool max-stack sizing, durability depletion/breakage, multi-step Survival recipe crafting, `WindowSlotView` container click / `3x3` crafting / drag-split, `RuntimeDataPack` recipe/tag/block-loot JSON loading, Enchanting Table/Anvil/Grindstone/Mending, Brewing Stand recipes & `tipped_arrow` imbue crafting, plus Boat/Minecart/Rail/Fishing Rod/Lead recipes |
| `sky-block-entity` | `2` | `27`-slot `ChestBlockEntity` deposit/withdraw/drain, `FurnaceBlockEntity` `200`-tick smelting, and `BrewingStandBlockEntity` `400`-tick brew & `20`-use Blaze Powder fuel |
| `sky-effects` | `2` | All `40` `Registries.MOB_EFFECT` entries & `46` `Registries.POTION` mappings, `Regeneration`/`Poison`/`Wither`/`Strength`/`Resistance`/expiration ticking |
| `sky-entity` | `6` | Fall damage, `10`-tick hurt immunity, `Protection`/`Feather Falling` EPF, food consumption, drowning air supply, lava/fire burning & water extinguishment, hostile Zombie pursuit AI, ore loot drops, magnetic `WorldXpOrb`, animal breeding + baby growth, Sheep shearing, Boats/Minecarts + Powered Rails, Horse taming/equipment, and elastic Leads |
| `sky-projectile` | `2` | `WorldArrow` ballistic flight (`Power` scaling) & swept-AABB target intersection, plus `WorldFishingHook` cast trajectory, water bobbing, bite countdown & loot rolling |
| `sky-command` | `1` | Brigadier root command, sub-argument (`/difficulty`, `/enchant`, `/spawnmob horse|donkey|mule`, all `40` `/effect` names) & operator player-name `Tab` completion |
| `sky-api` | `1` | Native `SkyPlugin` event dispatch & cancellation |
| `sky-scripting` | `1` | `.lua` script parsing, custom command placeholders, MOTD override & chat word filtering |
| `sky-server` (unit + `integration_suite`) | `6` | `server.properties` (incl. `level-seed`) / `solara-sky.toml` config, JSON ACL (`ops`/`whitelist`/`bans`), `TickProfiler` MSPT/TPS math, material `sounds.rs` sound-group mapping (incl. brewing/potion splash/fishing/saddle/armor), and end-to-end cross-crate Survival/Armor/XP/Arrow/Effects/Lighting integration |

---

## 3. Live End-to-End Validation Procedures

1. **Server Startup Smoke Check:**
   ```bash
   cargo run --bin solara-sky -- --help
   ```
2. **Live Protocol & Gameplay Modes Verified:**
   - Server List Ping (`Status` JSON protocol `777` + latency `Pong`)
   - `Configuration` (`minecraft:core` `26.3` pack negotiation + `32` registries + `773` tags) -> `Play` chunk streaming
   - Survival block breaking/placing, dynamic Torch/Glowstone re-lighting, Chest/Double Chest/Furnace/Crafting Table/Brewing Stand (`400`-tick brew + `20`-use fuel)/Enchanting Table/Anvil/Grindstone/Equine Mount `OPEN_SCREEN`/`MOUNT_SCREEN_OPEN` + `CONTAINER_CLICK`/`CONTAINER_BUTTON_CLICK`/`RENAME_ITEM` windows, live `EXPERIENCE_ORB` spawning & collection, hoe tilling -> farmland -> wheat planting -> Bone Meal growth (`LEVEL_EVENT(1505)`), splash & lingering potion throws (`AreaEffectCloud` + `LEVEL_EVENT(2002)`), potion drinking -> `glass_bottle` return, Minecarts & Rails (`rail`/`detector_rail` powered trigger), Boats (`PADDLE_BOAT` + water buoyancy), Horses/Donkeys/Mules (taming/saddle/diamond armor/`MOUNT_SCREEN_OPEN`), Leads (`SET_ENTITY_LINK`), Fishing rod cast/bite/reel, `--singleplayer-local` loopback E2E, `/craft`, `/effect` (all `40` effects), `/give potion|splash_potion|lingering_potion|tipped_arrow`, `/xp`, `/enchant`, `/spawnmob horse|donkey|mule`, `/time`, `/weather`, Bow arrow firing, Bed respawn/night-skip, and PvP/PvE combat.
3. **Continuous Integration (`.github/workflows/ci.yml`):**
   - Runs automatically on every push and PR across **`Format Check`**, **`ubuntu-latest`**, and **`windows-latest`**.

---

## 4. Known Scope Limitations (Tracked for Phases `21–45`)

- Nether & End dimensions (`Phases 21–24`), Redstone (`Phases 26–29`), and Villages (`Phase 32`) are planned in `PHASES.md` (`Phases 21–45`) and are intentionally not marked complete yet.

---

> **NOT AN OFFICIAL MINECRAFT PRODUCT. NOT APPROVED BY OR ASSOCIATED WITH MOJANG OR MICROSOFT.**
