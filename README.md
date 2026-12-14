# Solara-Sky

A fast, lightweight, open-source **Minecraft: Java Edition** server written in native Rust, built for low latency, low memory usage, and zero garbage-collection stalls.

> **Status:** Active development — **Stage 0, Stage 1 (`Phases 0–18`) & Stage 2 Phases 19–20 Complete** across **13 modular crates** (`67/67` automated tests passing): MC `26.3` (`777`) login/auth, Velocity & BungeeCord forwarding, Folia-style `rayon` multi-core regionized ticking, TPS/MSPT profiler, `sky-api` + `.lua` `sky-scripting` plugins, 5-biome Overworld terrain/structures/ores, runtime Vanilla data-pack loader (`1,669+` recipes, `1,187+` block loot tables & `236+` item tags) + Recipe Book auto-fill, full container windows (`3x3` Crafting Table, `27`/`54`-slot Chest & Double Chest, Furnace/Smoker/Blast Furnace, Brewing Stand, Enchanting Table, Anvil, Grindstone, and Equine Mount Inventory), Brewing Stand alchemy (`400`-tick brew, `20`-use Blaze Powder fuel, full MC `26.3` `46`-potion recipe graph, splash & lingering potions, `AreaEffectCloud`, `tipped_arrow` imbue crafting & effects), all `40/40` Vanilla `Registries.MOB_EFFECT` status effects, Boats/Chest Boats, Minecarts & Rails (`rail`/`powered_rail`/`detector_rail`/`activator_rail`), tameable Horses/Donkeys/Mules (armor/saddle/chest), Leads (`SET_ENTITY_LINK`), Fishing bobbers (`WorldFishingHook`) & loot, `117`-schema generated block-state placement, scheduled cellular water/lava flow, buckets, drowning & fire/lava damage, server `SOUND`/`SOUND_ENTITY` dispatch & `textures` profile forwarding, singleplayer loopback (`--singleplayer-local`), core admin commands (`/seed`, `/difficulty`, `/gamemode`, `/tp`, `/give`, `/kill`, `/enchant`, `/effect`, `/spawnmob`), core enchantments, magnetic `EXPERIENCE_ORB` drops, farming & animal breeding.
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
- `crates/sky-inventory` — Zero-alloc `Copy` `ItemStack` with inline enchantments/custom name/repair cost/durability/`potion_id`, 36-slot `PlayerInventory` + 4 Armor slots, Enchanting Table / Anvil / Grindstone rules (`enchantments.rs`), Brewing Stand recipe graph & tipped arrow imbue (`brewing.rs`), container window transaction engine (`OPEN_SCREEN` / `CONTAINER_CLICK`), and runtime data-pack recipe/loot/tag loader (`1,669+` recipes)
- `crates/sky-block-entity` — Persistent 27-slot `ChestBlockEntity` storage, Folia-ticked `FurnaceBlockEntity` ore/food smelting, and `BrewingStandBlockEntity` (`400`-tick brew & `20`-use Blaze Powder fuel)
- `crates/sky-effects` — All `40` MC `26.3` `Registries.MOB_EFFECT` effects (`0..=39`), all `46` `Registries.POTION` definitions, server-ticked buffs/debuffs (Strength/Weakness, Haste/Conduit Power/Mining Fatigue, Fire Resistance, Water Breathing, Slow Falling, Invisibility, Glowing, Jump Boost, Poison, Wither, Hunger, Health Boost, Absorption, Night Vision, Regeneration, Resistance) and Golden Apple buffs
- `crates/sky-entity` — Survival `PlayerVitals` (health, max_health/Health Boost, golden Absorption hearts, hunger, armor + Protection/Feather Falling EPF reduction, Jump Boost & Slow Falling fall modifiers), melee knockback, floating `WorldItemDrop` loot, magnetic `WorldXpOrb` (`EXPERIENCE_ORB`), `WorldVehicle` (`Boat`/`ChestBoat`/`Minecart` variants & rail/water physics), and 11-species `WorldMob` AI (incl. tameable/chested `Horse`/`Donkey`/`Mule`, breeding, baby mobs, leashes & Sheep shearing)
- `crates/sky-projectile` — Ballistic 3D `WorldArrow` projectiles (with `tipped_arrow` `potion_id` transfer), `WorldThrownPotion` (`SPLASH_POTION` / `LINGERING_POTION`), `WorldAreaEffectCloud` (`AREA_EFFECT_CLOUD` decay & periodic ticks), and `WorldFishingHook` (`FISHING_BOBBER` water bobbing, `Lure` countdown & loot)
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
- [TESTING.md](./TESTING.md) — Build/lint/test commands, `67/67` test breakdown & CI validation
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
