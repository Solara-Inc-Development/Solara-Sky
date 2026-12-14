# DECISIONS.md — Solara-Sky Architecture Decision Records

This document records key technical decisions and the engineering reasoning behind `Solara-Sky`.

---

## ADR-001: Native Rust Core (~90%+) with Pragmatic Auxiliary Scripting
- **Decision:** Build the core networking, world storage, lighting, physics, and tick scheduler in native Rust (`edition = "2024"`, `rust-version = "1.88"`), while supporting lightweight `.lua` server plugins (`sky-scripting`) and build/CI scripts.
- **Reasoning:** Eliminates JVM garbage-collection pauses and reduces baseline RAM consumption dramatically while still letting server administrators customize commands, MOTD, and chat filters via simple `.lua` scripts without recompiling Rust.

## ADR-002: 100% Standard Minecraft: Java Edition Wire Compatibility
- **Decision:** Speak pure standard Minecraft: Java Edition `26.3` (protocol `777`) on the wire with zero mandatory custom protocol extensions.
- **Reasoning:** Guarantees that any unmodified Vanilla, Fabric, NeoForge, Velocity/BungeeCord, or `Solara-Ground` client can join seamlessly.

## ADR-003: Data-Driven Codegen (`tools/mc-codegen`) Instead of Hand-Maintained IDs
- **Decision:** Generate all block state ranges (`35,723` states), packet IDs, synchronized registries (`32`), network tags (`773`), items (`1,658`), entities (`161`), sounds (`1,991`), particles (`128`), and effects (`40`) from official Mojang `--reports` JSON outputs.
- **Reasoning:** Prevents off-by-one protocol bugs and makes upgrading across Minecraft releases fast and deterministic while redistributing zero Mojang copyrighted assets.

## ADR-004: Zero-Copy `Bytes` Chunk Packet Cache with Targeted Invalidation
- **Decision:** Cache encoded `ClientboundLevelChunkWithLightPacket` payloads as reference-counted `bytes::Bytes` and invalidate/re-encode only when blocks or emissive lights (`torch`, `glowstone`) mutate.
- **Reasoning:** Avoids re-serializing `24` chunk sections and `48` light nibble arrays when multiple players stream the same spawn/region chunks.

## ADR-005: First-Class Online, Offline & Proxy-Forwarded Modes
- **Decision:** Support `online-mode=true` (RSA-1024 + Mojang `hasJoined` + `AES-128-CFB8`), `online-mode=false` (MD5 `OfflinePlayer:` UUIDv3), **Velocity modern forwarding** (`HMAC-SHA256`), and **BungeeCord** forwarding out of the box.
- **Reasoning:** Matches real-world Paper/Purpur deployment topologies ranging from standalone survival servers to multi-backend proxy networks.

## ADR-006: Clean-Room GPL-3.0 Implementation with Zero Mojang Code/Asset Redistribution
- **Decision:** License `Solara-Sky` under `GPL-3.0-only` and implement all server logic cleanly from protocol specifications without copying decompiled Mojang source code or bundling Mojang `.jar` files.
- **Reasoning:** Protects the project and its users from copyright/DMCA enforcement while keeping the server permanently free and open-source.

## ADR-007: Playable-First 7-Stage / 46-Phase Roadmap
- **Decision (2026-11-29):** Re-plan from `Phase 0–30` to `Phase 0–45`, grouped into `Stage 0`–`Stage 6`. Stage 1 (`Phases 11–18`) is reserved for everything required for a fully playable survival experience (mining, real container windows, all Vanilla recipes, block shapes, fluids, sounds, singleplayer loopback, enchanting, farming) before dimensions, redstone, and long-tail content.
- **Reasoning:** Delivers a usable server early, keeps each phase small enough to test and CI-verify, and avoids building advanced systems on top of incomplete core mechanics.

## ADR-008: Runtime Loading of Official Game Data (Recipes, Loot Tables, Tags)
- **Decision:** Vanilla recipes, loot tables, and similar data will be read at runtime from the server admin's own locally obtained official game data, and never committed to this repository.
- **Reasoning:** Avoids hand-coding thousands of entries, keeps version updates fast, and keeps the repository free of Mojang-copyrighted data.

## ADR-009: Clean-Room Only — No Code From Other Reimplementations of Uncertain Provenance
- **Decision:** Do not import or port source code from third-party Minecraft reimplementations whose provenance may include decompiled Mojang code, regardless of their stated open-source license. General-purpose crates from `crates.io` remain allowed.
- **Reasoning:** An open-source license on a derivative work does not remove Mojang's rights; importing such code could taint this project and expose it to takedown.

## ADR-010: Deduplicated Mixed-Radix Property Schemas for All `35,723` Block States
- **Decision (Phase 14):** Generate `117` deduplicated alphabetical `PROPERTY_SCHEMAS` in `tools/mc-codegen` with a `u16` `schema_idx` per `BlockRange`, verifying at codegen time that all `35,723` block states follow exact mixed-radix Cartesian offsets.
- **Reasoning:** Enables `O(1)`, zero-allocation `state_property`, `with_state_property`, and `parse_block_state_spec` across all `1,286` MC `26.3` blocks using only ~4 KB of static table data instead of bloating binary size with `35,723` string maps.

## ADR-011: Zero-Allocation `Copy` `ItemStack` with Inline Component Metadata
- **Decision (Phase 18):** Store item enchantments (`[(u8, u8); 8]`), custom Anvil rename text (`[u8; 50]`), `repair_cost`, `damage`, and `potion_id` (`Phase 19`, `u8`, `NO_POTION_ID = u8::MAX`) directly inline inside `ItemStack` so it remains `Copy` with zero heap allocations, while serializing exact MC `26.3` wire components (`damage=3`, `custom_name=6`, `enchantments=13`, `repair_cost=19`, `stored_enchantments=45`, `potion_contents=53`) on the network boundary.
- **Reasoning:** Keeps hot inventory, container click, furnace, brewing stand, and tick loops cache-friendly and allocation-free while maintaining 100% Vanilla `26.3` wire compatibility across Enchanting Tables, Anvils, Grindstones, and Brewing Stands.

---

> **NOT AN OFFICIAL MINECRAFT PRODUCT. NOT APPROVED BY OR ASSOCIATED WITH MOJANG OR MICROSOFT.**
