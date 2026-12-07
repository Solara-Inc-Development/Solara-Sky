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

## 2. Current Automated Test Results (`Phase 16` Baseline)

**Total Passing Tests:** **`56 / 56`** (`0` failures, `0` warnings on `rustc 1.100.0` across Linux `x86_64` and Windows `x86_64`)

| Crate / Target | Tests | Validated Subsystems |
| :--- | :---: | :--- |
| `mc-codegen` | `2` | Generated MC `26.3` packet IDs, registries, and network tags |
| `sky-data` | `1` | Generated MC `26.3` (`777`) item, entity, sound, particle & mob effect lookups |
| `sky-protocol` | `18` | `VarInt`/`VarLong`, network NBT, zlib frame bounds, `AES-128-CFB8` stream crypto, offline UUIDv3, `LoginFinished` `26.3` `session_id`, BungeeCord & Velocity `HMAC-SHA256` forwarding, `PlayLogin` `26.3`, survival/inventory/`WorldClock`/suggestion codecs, `BLOCK_DESTRUCTION`, `PLAYER_INPUT`, `SET_ENTITY_DATA`, `OPEN_SCREEN`/`CONTAINER_*`, `SOUND`/`SOUND_ENTITY`, and `PLAYER_INFO_UPDATE` `textures` properties |
| `sky-world` | `16` | `PalettedBlocks` bit-storage promotion, `5`-biome terrain & structure generation, `24`-section Sky/Block BFS lighting (`torch`/`wall_torch` `14`, `glowstone`/`lantern`/`lava`/`fire` `15`), Anvil `.mca` round-trip persistence, `mining` hardness/harvest/crack-stage math, `placement` stairs/double-slabs/fences/walls/2-block doors/beds/wall-torches/lanterns/logs/double-chests, and `fluids` cellular flow/slope lookahead/infinite water/obsidian-cobble reactions/buckets |
| `sky-inventory` | `4` | Stack merging, tool max-stack sizing, durability depletion/breakage, multi-step Survival recipe crafting, `WindowSlotView` container click / `3x3` crafting / drag-split, and `RuntimeDataPack` recipe/tag/block-loot JSON loading |
| `sky-block-entity` | `1` | `27`-slot `ChestBlockEntity` deposit/withdraw/drain & `FurnaceBlockEntity` `200`-tick ore/gold/food smelting |
| `sky-effects` | `1` | Status effect duration ticking, `Regeneration` healing cadence, `Strength` bonus & `Resistance` mitigation |
| `sky-entity` | `4` | Fall damage, `10`-tick hurt immunity, food consumption, drowning air supply, lava/fire burning & water extinguishment, hostile Zombie pursuit AI & ore loot drops |
| `sky-projectile` | `1` | `WorldArrow` ballistic flight & swept-AABB target intersection |
| `sky-command` | `1` | Brigadier root command, sub-argument & operator player-name `Tab` completion |
| `sky-api` | `1` | Native `SkyPlugin` event dispatch & cancellation |
| `sky-scripting` | `1` | `.lua` script parsing, custom command placeholders, MOTD override & chat word filtering |
| `sky-server` (unit + `integration_suite`) | `5` | `server.properties` / `solara-sky.toml` config, JSON ACL (`ops`/`whitelist`/`bans`), `TickProfiler` MSPT/TPS math, material `sounds.rs` sound-group mapping, and end-to-end cross-crate Survival/Armor/XP/Arrow/Effects/Lighting integration |

---

## 3. Live End-to-End Validation Procedures

1. **Server Startup Smoke Check:**
   ```bash
   cargo run --bin solara-sky -- --help
   ```
2. **Live Protocol & Gameplay Modes Verified:**
   - Server List Ping (`Status` JSON protocol `777` + latency `Pong`)
   - `Configuration` (`minecraft:core` `26.3` pack negotiation + `32` registries + `773` tags) -> `Play` chunk streaming
   - Survival block breaking/placing, dynamic Torch/Glowstone re-lighting, Chest/Double Chest/Furnace/Crafting Table `OPEN_SCREEN` + `CONTAINER_CLICK` windows, `/craft`, `/effect`, `/xp`, `/time`, `/weather`, Bow arrow firing, Bed respawn/night-skip, and PvP/PvE combat.
3. **Continuous Integration (`.github/workflows/ci.yml`):**
   - Runs automatically on every push and PR across **`Format Check`**, **`ubuntu-latest`**, and **`windows-latest`**.

---

## 4. Known Scope Limitations (Tracked for Phases `17–45`)

- Singleplayer loopback (`--singleplayer-local`), enchanting/farming, Redstone, and Nether/End dimensions are planned in `PHASES.md` (`Phases 17–45`) and are intentionally not marked complete yet.

---

> **NOT AN OFFICIAL MINECRAFT PRODUCT. NOT APPROVED BY OR ASSOCIATED WITH MOJANG OR MICROSOFT.**
