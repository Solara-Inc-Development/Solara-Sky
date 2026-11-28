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

---

> **NOT AN OFFICIAL MINECRAFT PRODUCT. NOT APPROVED BY OR ASSOCIATED WITH MOJANG OR MICROSOFT.**
