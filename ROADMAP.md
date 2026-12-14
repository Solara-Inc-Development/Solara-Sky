# ROADMAP.md — Solara-Sky Long-Term Roadmap

`Solara-Sky` is built in **7 stages (`Stage 0` – `Stage 6`, `Phases 0–45`)** toward complete **Vanilla Minecraft: Java Edition `26.3` gameplay parity** with native Rust multi-core performance.

The roadmap is **playable-first**: Stage 1 makes the server a fully playable survival experience. Later stages add more content on top of that base.

See [PHASES.md](./PHASES.md) for the per-phase table.

---

## Stage 0: Core Engine & Survival Foundation (`Phases 0–10`) — DONE
- Full MC `26.3` (`777`) protocol, Online/Offline auth, Velocity & BungeeCord forwarding, `32` registries & `773` tags.
- `13` modular crates, multi-core `5`-biome Overworld terrain + caves + ores + structures, `24`-section Sky/Block lighting + dynamic Torch/Glowstone light, async Anvil `.mca` saving, Folia-style ticking.
- Basic survival loop: health/hunger, PvE/PvP, Armor & Shields, Bow/Arrows, `8` mobs, Chests, Furnaces, drops/pickup, `30` recipes, XP, Potion Effects, Beds, Day/Night, Weather, `sky-api` + `.lua` plugins, JSON ACL.

## Stage 1: Fully Playable Survival Game (`Phases 11–18`) — DONE
- Block hardness, tool tiers, crack stages, item durability, sneak/sprint sync.
- Real Vanilla container windows (Crafting Table, Chests, Furnaces, Enchanting Table, Anvil, Grindstone).
- All `1,200+` Vanilla recipes and block loot loaded at runtime from the admin's local official game data (never stored in this repository).
- Directional block placement (stairs, slabs, fences, doors, ...), flowing water/lava + buckets.
- Sound events, skin/cape forwarding, singleplayer loopback mode, seeds & core admin commands.
- Enchanting, Anvil, Grindstone, core enchantments, XP orbs, crops, bone meal, animal breeding & shears.

## Stage 2: Beat-the-Game Progression (`Phases 19–25`) — IN PROGRESS (`Phases 19–20` DONE)
- [x] **Phase 19:** Brewing Stand, all `40` status effects, splash & lingering potions, `AreaEffectCloud`, and tipped arrows.
- [x] **Phase 20:** Boats, minecarts + rails (powered/detector/activator), tameable Horses/Donkeys/Mules, mount chests & equipment, leads, and fishing.
- [ ] **Phases 21–25:** **The Nether** (portals, fortresses, bastions, piglins, **Wither**, beacons, Netherite smithing), **The End** (strongholds, **Ender Dragon**, End Cities, shulkers, **Elytra**), Advancements, statistics, Hardcore & Spectator.

## Stage 3: Redstone & Automation (`Phases 26–29`)
- Full `0..15` redstone, repeaters, comparators, pistons (`12`-block push + slime/honey), hoppers, dispensers, crafter, observers, TNT explosions, falling blocks, armor stands.

## Stage 4: Full World (`Phases 30–36`)
- All `50+` Overworld & cave biomes, dungeons, mineshafts, temples, villages + `15` professions + trading, raids, ocean monuments, woodland mansions, ancient cities (**Warden**), trial chambers (**Mace**, Breeze) and `26.3` additions.

## Stage 5: Complete Content & Extensibility (`Phases 37–42`)
- All `161` entities, all utility blocks/items, creative mode, full Brigadier commands, scoreboards, custom datapacks, and a pure-Rust plugin SDK (with sandboxed WASM).

## Stage 6: Extreme Optimization & Release (`Phases 43–45`)
- SIMD worldgen/lighting, lock-free region queues, zero-allocation packet paths, `1,000+` bot stress tests, differential parity testing against Vanilla, security fuzzing, and production release hardening.

---

> **NOT AN OFFICIAL MINECRAFT PRODUCT. NOT APPROVED BY OR ASSOCIATED WITH MOJANG OR MICROSOFT.**
