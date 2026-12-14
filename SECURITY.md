# SECURITY.md — Solara-Sky Security Architecture & Policy

`Solara-Sky` treats every incoming TCP connection and client packet as untrusted network input.

---

## 1. Core Security Architecture

### 1.1 Zero-Panic Untrusted Input Parsing
- `sky-protocol` enforces bounded `VarInt`/`VarLong` decoding (maximum `5` / `10` bytes), bounded UTF-8 string lengths (including Anvil `RENAME_ITEM` `50`-char cap), bounded byte-array allocations, bounded `LpVec3` entity interaction decoding, and recursion-depth-limited network NBT parsing.
- Production packet, NBT, chunk, `.lua` script, and config decoders return typed `Result` errors (`thiserror`) rather than panicking via `.unwrap()` / `.expect()`, ensuring malformed frames disconnect only the offending socket without affecting server uptime.
- Server-authoritative container and progression checks validate Enchanting Table offer indices, XP levels, Lapis counts, Anvil XP costs, Grindstone slot bounds, and entity interaction reach before mutating inventory or world state.

### 1.2 Frame Bounds, Decompression Caps & Rate Limiting
- Maximum wire frame size is capped (`max_packet_bytes` in `solara-sky.toml`, bounded by `MAX_WIRE_FRAME_BYTES`) before allocation.
- Zlib packet decompression enforces strict uncompressed payload bounds to defeat zip-bomb / decompression-amplification attacks.
- Per-connection sliding-window packet rate limiting (`packet_rate_limit_per_sec`) automatically drops packet floods.

### 1.3 Cryptography & Session Verification (`online-mode=true`)
- Generates a fresh `1024`-bit RSA keypair at server startup, verifies a `4`-byte CSPRNG challenge token (`OsRng` / `thread_rng`), validates player identity against Mojang's HTTPS `sessionserver.mojang.com/session/minecraft/hasJoined` endpoint (`rustls-tls`), and encrypts all subsequent traffic with `AES-128-CFB8`.

### 1.4 Proxy Forwarding Hardening (`solara-sky.toml`)
- Proxy forwarding (`Velocity` / `BungeeCord`) is **disabled by default** (`mode = "none"`) so untrusted direct clients cannot spoof forwarded headers.
- Velocity modern forwarding (`velocity:player_info`) verifies the `32`-byte `HMAC-SHA256` tag in constant time (`hmac` crate) using the shared `velocity_secret` before trusting player UUID, username, or IP.

### 1.5 Access Control & Sandboxed Scripting
- Persistent JSON ACL (`ops.json`, `whitelist.json`, `banned-players.json`) enforces ban and whitelist checks during login prior to entering Play state, and gates operator commands (`/op`, `/deop`, `/kick`, `/ban`, `/pardon`, `/whitelist`, `/save`).
- `sky-scripting` executes declarative `.lua` plugin rules in pure memory-safe Rust without exposing raw OS shell execution.

---

## 2. Deployment Recommendations

1. Keep `online-mode=true` in `server.properties` unless running behind an authenticated Velocity/BungeeCord proxy.
2. When using `mode = "velocity"` or `mode = "bungeecord"`, firewall the backend `Solara-Sky` port so only your trusted proxy host can reach it.
3. Never commit `solara-sky.toml` containing a live `velocity_secret` to public repositories.

---

## 3. Reporting a Vulnerability

Please report security vulnerabilities privately via GitHub Security Advisories on `https://github.com/Solara-Inc-Development/Solara-Sky` rather than opening a public issue containing exploit payloads.

---

> **NOT AN OFFICIAL MINECRAFT PRODUCT. NOT APPROVED BY OR ASSOCIATED WITH MOJANG OR MICROSOFT.**
