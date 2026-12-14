# Solara-Sky

A fast, lightweight, open-source **Minecraft: Java Edition** server written in native Rust, built for low latency, low memory usage, and zero garbage-collection stalls.

> **Status:** Active development — **Stage 0 & Stage 1 (`Phases 0–18`) Complete** across **13 modular crates** (`60/60` automated tests passing on Linux & Windows): MC `26.3` (`777`) login/auth, Velocity & BungeeCord forwarding, Folia-style `rayon` multi-core regionized ticking, TPS/MSPT profiler, `sky-api` + `.lua` `sky-scripting` plugins, 5-biome Overworld terrain/structures/ores, runtime Vanilla data-pack loader (`1,669+` recipes, `1,187+` block loot tables & `236+` item tags) + Recipe Book auto-fill, full container windows (`3x3` Crafting Table, `27`/`54`-slot Chest & Double Chest, Furnace/Smoker/Blast Furnace, Enchanting Table, Anvil & Grindstone), `117`-schema generated block-state placement (Stairs inner/outer corners, Double Slabs, Fences/Walls/Panes connections, 2-block Doors/Beds, Trapdoors, Wall Torches, Lanterns, Log axes, Anvils, Grindstones & Waterlogging), scheduled cellular water (`5`-tick) & lava (`30`-tick) flow (`0..7`/falling `8`), infinite water sources, lava+water cobblestone/stone/obsidian generation, buckets, drowning & fire/lava damage, server `SOUND` (`0x77`) / `SOUND_ENTITY` (`0x76`) dispatch & `textures` profile forwarding, singleplayer loopback (`--singleplayer-local`), world seeds, core admin commands (`/seed`, `/difficulty`, `/gamemode`, `/tp`, `/give`, `/kill`, `/enchant`), core enchantments (`Efficiency`, `Fortune`, `Silk Touch`, `Unbreaking`, `Mending`, `Sharpness`, `Protection`, `Power`, `Feather Falling`), magnetic `EXPERIENCE_ORB` drops, farmland/hoe tilling, `wheat`/`carrots`/`potatoes`/`beetroots` growth & Bone Meal, animal breeding + baby mobs, Sheep shearing, block hardness & durability, dynamic lighting, 8 Overworld mobs, 3D Bow/Arrow projectiles, Armor & Shield defense, XP levels, Status Potion Effects, weather & async Anvil `.mca` persistence.
> **Target Minecraft Version:** Java Edition **26.3** (*Wilderness Bound*, protocol **`777`**)
> **Supported Platforms:** Windows & Linux

## Goals

- **100% Standard Java Edition Protocol Compatibility:** Works with any standard Java client (Vanilla, Fabric, `Solara-Ground`, etc.).
- **Online & Offline Mode:** Toggleable via standard `server.properties` (`online-mode=true/false`), with full RSA-1024 + AES-128-CFB8 encryption and Mojang session verification in online mode.
- **First-Class Proxy Support:** Native **Velocity modern forwarding** (HMAC-SHA256) and **BungeeCord** IP forwarding via `solara-sky.toml`.
- **Fast Version Updates:** Built-in `tools/mc-codegen` imports official Mojang data reports (`--reports`) for packet IDs, block states, and registries.
- **Extensible Architecture:** Clean `sky-api` crate + `.lua` scripting (`sky-scripting`) for server customization.

## Workspace Layout

- `crates/sky-data` — Generated MC `26.3` (`777`) items (`1,658`), entity types (`161`), sound events (`1,991`), particles (`128`), and mob effects (`40`)
- `crates/sky-protocol` — MC `26.3` (`777`) protocol primitives (`VarInt`, NBT, compression, AES-128-CFB8 crypto, packets, survival/combat codecs, Velocity/BungeeCord forwarding)
- `crates/sky-world` — Bit-packed paletted chunk storage, `117`-schema generated block property tables, Vanilla block-state placement & neighbor connection solver, scheduled cellular fluid & fire engine (`fluids.rs`), farming/crops/hydration/Bone Meal/Fortune (`farming.rs`), mining hardness/tier/Efficiency math, `rayon` multi-core terrain/cave/tree generator, 24-section Sky/Block lighting, and async Anvil (`.mca`) persistence
- `crates/sky-inventory` — Zero-alloc `Copy` `ItemStack` with inline enchantments/custom name/repair cost/durability, 36-slot `PlayerInventory` + 4 Armor slots, Enchanting Table / Anvil / Grindstone rules (`enchantments.rs`), container window transaction engine (`OPEN_SCREEN` / `CONTAINER_CLICK`), and runtime data-pack recipe/loot/tag loader (`1,669+` recipes)
- `crates/sky-block-entity` — Persistent 27-slot `ChestBlockEntity` storage and Folia-ticked `FurnaceBlockEntity` ore/food smelting (`raw_iron`, `raw_gold`, `sand`, `cobblestone`, `beef`, `porkchop`, `potato`)
- `crates/sky-effects` — Server-ticked Status Potion Effects (`Speed`, `Strength`, `Regeneration`, `Resistance`, `Night Vision`) and Golden Apple buffs
- `crates/sky-entity` — Survival `PlayerVitals` (health, hunger, armor + Protection/Feather Falling EPF mitigation, XP levels, fall damage, regen), melee knockback, floating `WorldItemDrop` loot, magnetic `WorldXpOrb` (`EXPERIENCE_ORB`), and 8-species `WorldMob` AI with breeding, baby mobs & Sheep shearing
- `crates/sky-projectile` — Ballistic 3D `WorldArrow` projectiles (`minecraft:arrow`) with swept AABB mob/PvP hit detection and shooter XP rewards
- `crates/sky-command` — Brigadier-style command catalog and `Tab` auto-completion engine
- `crates/sky-api` — Native Rust server plugin & event SDK (`SkyPlugin`)
- `crates/sky-scripting` — Lightweight `.lua` plugin loader (`plugins/*.lua`) for custom commands, MOTD overrides, and chat filters without recompiling Rust
- `crates/sky-server` — Standalone `solara-sky` server binary, Folia-style parallel region ticker, TPS/MSPT profiler, and `ops.json`/`whitelist.json`/`banned-players.json` ACL
- `tools/mc-codegen` — Code generator from Mojang official `--reports` JSON

## Documentation Index

- [ARCHITECTURE.md](./ARCHITECTURE.md) — Internal multi-crate architecture & concurrency design
- [FEATURES.md](./FEATURES.md) — Implemented, partial, and planned feature matrix
- [PHASES.md](./PHASES.md) — Complete `Phase 0` – `Phase 45` development tracker (7 stages)
- [ROADMAP.md](./ROADMAP.md) — Long-term 7-stage, playable-first Vanilla `26.3` parity & optimization roadmap
- [DECISIONS.md](./DECISIONS.md) — Technical Architecture Decision Records (ADRs)
- [TESTING.md](./TESTING.md) — Build/lint/test commands, `60/60` test breakdown & CI validation
- [SECURITY.md](./SECURITY.md) — Network hardening, encryption, proxy verification & disclosure policy
- [BRANDING.md](./BRANDING.md) — Solara brand guidelines & Mojang EULA compliance
- [CHANGELOG.md](./CHANGELOG.md) — Chronological milestone & commit history

## Building & Testing

```bash
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
cargo run --bin solara-sky
```

## License & Legal Notice

Licensed under the **GNU General Public License v3.0** — see [LICENSE](./LICENSE).

`Solara-Sky` is an independent, clean-room Rust implementation of the Minecraft: Java Edition server protocol and contains zero Mojang code or redistributed game assets.

> **NOT AN OFFICIAL MINECRAFT PRODUCT. NOT APPROVED BY OR ASSOCIATED WITH MOJANG OR MICROSOFT.**
