# ARCHITECTURE.md — Solara-Sky Technical Architecture

`Solara-Sky` is a standalone, modular **13-crate** Cargo workspace implementing a high-performance native Rust server for **Minecraft: Java Edition `26.3` (protocol `777`)**.

---

## 1. Crate Dependency & Layer Map

```mermaid
flowchart TD
    Data["sky-data (Generated 26.3 Registries)"] --> Proto["sky-protocol (Framing, Crypto, NBT, Packets)"]
    Data --> World["sky-world (Paletted Chunks, Terrain, Lighting, Anvil)"]
    Proto --> World
    Data --> Inv["sky-inventory (ItemStack, 36+4 Slots, 30 Recipes)"]
    Inv --> BlockEnt["sky-block-entity (Chest & Furnace Block Entities)"]
    Data --> Effects["sky-effects (Server-Ticked Status Potion Effects)"]
    Data --> Entity["sky-entity (PlayerVitals, Knockback, Drops, 8 Mobs)"]
    Data --> Proj["sky-projectile (3D Ballistic WorldArrow)"]
    Cmd["sky-command (Brigadier Catalog & Tab Complete)"] --> Server["sky-server (Async Net, Folia Ticker, ACL)"]
    Api["sky-api (Native Rust SkyPlugin Trait)"] --> Script["sky-scripting (Zero-FFI .lua Plugin Engine)"]
    Script --> Server
    Proto --> Server
    World --> Server
    Inv --> Server
    BlockEnt --> Server
    Effects --> Server
    Entity --> Server
    Proj --> Server
```

### Workspace Crates
| Crate | Responsibility |
| :--- | :--- |
| `crates/sky-data` | Generated clean-room MC `26.3` numeric tables (`1,658` items, `161` entity types, `1,991` sounds, `128` particles, `40` mob effects). |
| `crates/sky-protocol` | `VarInt`/`VarLong`, network NBT, zlib framing, RSA-1024 + `AES-128-CFB8` stream encryption, Velocity HMAC-SHA256 & BungeeCord forwarding, and Play/Survival packet codecs. |
| `crates/sky-world` | `24`-section (`Y = -64..319`) bit-packed `PalettedBlocks` storage, `117`-schema generated block property codecs, directional block-state placement & neighbor connection solver (`placement.rs`), scheduled cellular fluid/fire simulation (`fluids.rs`), block hardness/harvest tiers (`mining.rs`), `rayon` parallel 5-biome + cave + structure terrain generator, 4-bit nibble Sky/Block BFS lighting, and Anvil `.mca` region storage. |
| `crates/sky-inventory` | Compact `ItemStack` + durability, `PlayerInventory` (`36` main + `4` armor + offhand), `WindowSlotView` container click engine, and `RuntimeDataPack` loader (`1,669+` recipes, `1,187+` block loot tables, `236+` item tags). |
| `crates/sky-block-entity` | Persistent `27`-slot `ChestBlockEntity` and tick-driven `FurnaceBlockEntity` ore/food smelting. |
| `crates/sky-effects` | Server-ticked Status Potion Effects (`Speed`, `Strength`, `Regeneration`, `Resistance`, `Night Vision`) and Golden Apple buffs. |
| `crates/sky-entity` | `PlayerVitals` (health, hunger, saturation, XP levels, fall damage, hurt immunity, underwater `air_supply`/drowning & fire/lava ticks), melee knockback, `WorldItemDrop`, and `8`-species `WorldMob` AI. |
| `crates/sky-projectile` | Ballistic 3D `WorldArrow` flight physics (`gravity`, `drag`), swept-AABB mob/PvP hit detection, and XP rewards. |
| `crates/sky-command` | Command specification registry and `ClientboundCommandSuggestionsPacket` `Tab` auto-completer. |
| `crates/sky-api` | Native Rust plugin trait (`SkyPlugin`) and typed server events. |
| `crates/sky-scripting` | Lightweight pure-Rust `.lua` plugin interpreter loading `plugins/*.lua` at startup. |
| `crates/sky-server` | Binary entrypoint (`solara-sky`), `tokio` TCP listener, Folia-inspired region ticker, `SOUND`/`SOUND_ENTITY` material & combat audio dispatcher (`sounds.rs`), TPS/MSPT profiler, and JSON ACL (`ops`, `whitelist`, `banned-players`). |
| `tools/mc-codegen` | Offline code generator reading official Mojang `--reports` JSON outputs. |

---

## 2. Concurrency & Threading Separation

1. **Async Network I/O (`tokio` tasks):** Each client TCP socket runs in an isolated async task handling `AES-128-CFB8` stream decryption, zlib decompression, rate limiting, and `broadcast` fan-out without blocking other players.
2. **Parallel Worldgen & Region Ticking (`rayon`):** Chunk generation, initial lighting, and regionized entity/tick workloads run across `rayon` worker threads while holding fine-grained locks briefly and caching serialized chunk packets as zero-copy `bytes::Bytes`.
3. **Background Disk Persistence (`spawn_blocking`):** Dirty chunks flush atomically to `.mca` Anvil region files on background blocking threads so disk writes never stall the `50 ms` (`20 TPS`) tick loop.

---

> **NOT AN OFFICIAL MINECRAFT PRODUCT. NOT APPROVED BY OR ASSOCIATED WITH MOJANG OR MICROSOFT.**
