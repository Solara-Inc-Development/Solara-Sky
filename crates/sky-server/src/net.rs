use crate::admin::AccessControl;
use crate::config::{ProxyMode, ServerProperties, SkyConfig, parse_world_seed};
use crate::tick::TickProfiler;
use crate::world_state::{
    ActiveMining, BroadcastEvent, ConnectedPlayer, LiveWorld, MobInteractOutcome,
    OpenContainerState, to_wire_item,
};
use anyhow::{Context, Result, bail};
use rand::RngCore;
use rsa::pkcs8::EncodePublicKey;
use rsa::{Pkcs1v15Encrypt, RsaPrivateKey};
use serde::Deserialize;
use sky_api::{
    BlockChangeEvent, BlockChangeKind, ChatEvent, CommandEvent, PlayerPreLoginEvent, PluginManager,
    StatusPingEvent,
};
use sky_command::complete_command_input;
use sky_data::generated_effects::id as effect_id;
use sky_data::generated_items::id as item_id;
use sky_effects::{
    PlayerEffects, effect_id_from_name, effect_name, is_instantaneous, potion_color,
    potion_id_from_name, potion_name,
};
use sky_entity::{
    MobKind, PlayerVitals, VehicleKind, WorldItemDrop, WorldXpOrb, block_survival_drop,
};
use sky_inventory::recipes::CORE_RECIPES;
use sky_inventory::{
    ClickMode, ItemStack, MenuKind, PlayerInventory, ToolCategory, ToolTier, ench_id,
};
use sky_projectile::{WorldAreaEffectCloud, WorldArrow, WorldFishingHook};
use sky_protocol::buf::{PacketReader, PacketWriter};
use sky_protocol::config_play::{
    AcceptTeleportC2s, Difficulty, GAME_EVENT_CHANGE_GAME_MODE, GAME_EVENT_START_WAITING_CHUNKS,
    GameMode, KnownPack, PlayLoginS2c, PlayerActionC2s, UseItemOnC2s, decode_chat_command,
    decode_chat_message, decode_select_known_packs, encode_block_changed_ack, encode_block_update,
    encode_brand_payload, encode_change_difficulty, encode_enabled_features, encode_game_event,
    encode_nbt_disconnect, encode_player_position, encode_registry_data_known,
    encode_select_known_packs, encode_set_chunk_cache_center, encode_system_chat,
    encode_update_tags,
};
use sky_protocol::crypto::{MinecraftCipher, mojang_server_hash};
use sky_protocol::entities::{
    PlayerInfoEntry, encode_add_entity, encode_add_player_entity,
    encode_area_effect_cloud_metadata, encode_boat_metadata, encode_entity_metadata_ageable,
    encode_entity_metadata_full, encode_entity_metadata_with_effects, encode_entity_pose_and_flags,
    encode_experience_orb_metadata, encode_fishing_hook_metadata, encode_horse_metadata,
    encode_player_info_add, encode_player_info_remove, encode_remove_entities,
    encode_set_entity_link, encode_set_equipment, encode_set_passengers, encode_teleport_entity,
    encode_thrown_potion_metadata, encode_tipped_arrow_metadata,
};
use sky_protocol::error::ProtocolError;
use sky_protocol::frame::{MAX_WIRE_FRAME_BYTES, decode_frame_body, encode_frame};
use sky_protocol::packets::{
    ClientIntent, HandshakeC2s, LoginCompressionS2c, LoginCustomQueryAnswerC2s,
    LoginCustomQueryS2c, LoginDisconnectS2c, LoginFinishedS2c, LoginHelloC2s, LoginHelloS2c,
    LoginKeyC2s, ProfileProperty, ServerStatusJson, offline_player_uuid, parse_bungeecord_address,
};
use sky_protocol::survival::{
    CLIENT_CMD_PERFORM_RESPAWN, PlayerInputFlags, RecipeBookAddEntry, RecipeBookSettings,
    RecipeDisplay, SlotDisplay, WireItemStack, decode_attack_entity, decode_client_command,
    decode_command_suggestion, decode_container_button_click, decode_container_click,
    decode_container_close, decode_interact_entity, decode_move_vehicle, decode_paddle_boat,
    decode_place_recipe, decode_player_command, decode_recipe_book_change_settings,
    decode_recipe_book_seen_recipe, decode_rename_item, decode_use_item_rot, encode_animate,
    encode_block_destruction, encode_command_suggestions, encode_container_close,
    encode_container_set_content_full, encode_container_set_data, encode_container_set_slot_full,
    encode_entity_event, encode_hurt_animation, encode_level_event, encode_mount_screen_open,
    encode_open_screen, encode_place_ghost_recipe, encode_recipe_book_add,
    encode_recipe_book_settings, encode_remove_mob_effect, encode_respawn, encode_set_experience,
    encode_set_health, encode_set_player_inventory_slot_full, encode_set_time_26_3,
    encode_update_mob_effect, player_command_action,
};
use sky_protocol::velocity::{
    VELOCITY_MAX_SUPPORTED_VERSION, VELOCITY_PLAYER_INFO_CHANNEL, verify_velocity_player_info,
};
use sky_protocol::{generated_packets, generated_registries};
use sky_world::mining::{
    HarvestTier, HarvestTool, block_hardness, can_harvest_block, expected_break_ticks_enchanted,
};
use sky_world::{ChunkPos, generated_blocks};
use std::collections::HashSet;
use std::net::SocketAddr;
use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicI32, AtomicUsize, Ordering};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream;
use tracing::{debug, info, warn};
use uuid::Uuid;

const HOTBAR_BLOCKS: [u32; 9] = [
    generated_blocks::default_state::STONE,
    generated_blocks::default_state::COBBLESTONE,
    generated_blocks::default_state::OAK_PLANKS,
    generated_blocks::default_state::OAK_LOG,
    generated_blocks::default_state::DIRT,
    generated_blocks::default_state::GRASS_BLOCK,
    generated_blocks::default_state::SAND,
    generated_blocks::default_state::GLASS,
    generated_blocks::default_state::GLOWSTONE,
];

pub struct SharedServerState {
    pub props: ServerProperties,
    pub sky_cfg: SkyConfig,
    pub rsa_key: Option<(RsaPrivateKey, Vec<u8>)>,
    pub http: reqwest::Client,
    pub plugins: PluginManager,
    pub acl: AccessControl,
    pub profiler: TickProfiler,
    pub online_players: AtomicUsize,
    pub next_entity_id: AtomicI32,
    pub world: LiveWorld,
    pub singleplayer_local: bool,
    pub singleplayer_owner: std::sync::Mutex<Option<String>>,
    pub shutdown_notify: tokio::sync::Notify,
}

impl SharedServerState {
    pub fn new(
        config_dir: &Path,
        world_dir: &Path,
        props: ServerProperties,
        sky_cfg: SkyConfig,
        plugins: PluginManager,
        singleplayer_local: bool,
    ) -> Result<Self> {
        let rsa_key = if props.online_mode && sky_cfg.proxy.mode == ProxyMode::None {
            let mut rng = rand::thread_rng();
            let priv_key =
                RsaPrivateKey::new(&mut rng, 1024).context("generate 1024-bit RSA keypair")?;
            let pub_der = priv_key
                .to_public_key()
                .to_public_key_der()
                .context("encode SPKI DER public key")?
                .into_vec();
            Some((priv_key, pub_der))
        } else {
            None
        };

        let http = reqwest::Client::builder()
            .user_agent("Solara-Sky/0.1")
            .timeout(Duration::from_secs(10))
            .build()
            .context("build HTTP client")?;

        let acl = AccessControl::load_or_create(config_dir)?;
        let profiler = TickProfiler::new(sky_cfg.performance.target_tps);
        let radius = i32::from(props.view_distance.clamp(2, 16));
        let region_dir = world_dir.join("region");
        let seed = parse_world_seed(&props.level_seed);
        let difficulty = Difficulty::from_name(&props.difficulty);
        let world = LiveWorld::load_or_generate(region_dir, radius.min(6), seed, difficulty)?;

        Ok(Self {
            props,
            sky_cfg,
            rsa_key,
            http,
            plugins,
            acl,
            profiler,
            online_players: AtomicUsize::new(0),
            next_entity_id: AtomicI32::new(100),
            world,
            singleplayer_local,
            singleplayer_owner: std::sync::Mutex::new(None),
            shutdown_notify: tokio::sync::Notify::new(),
        })
    }
}

struct OnlinePlayerGuard<'a> {
    state: &'a SharedServerState,
    entity_id: i32,
    uuid: Uuid,
}

impl<'a> OnlinePlayerGuard<'a> {
    fn acquire(state: &'a SharedServerState, player: ConnectedPlayer) -> Self {
        let entity_id = player.entity_id;
        let uuid = player.uuid;
        state.online_players.fetch_add(1, Ordering::Relaxed);
        state.world.add_player(player);
        Self {
            state,
            entity_id,
            uuid,
        }
    }
}

impl Drop for OnlinePlayerGuard<'_> {
    fn drop(&mut self) {
        use generated_packets::play::clientbound as s2c;
        self.state.world.remove_player(self.entity_id);
        let prev = self.state.online_players.fetch_sub(1, Ordering::Relaxed);
        self.state.world.broadcast_others(
            self.entity_id,
            s2c::REMOVE_ENTITIES,
            encode_remove_entities(&[self.entity_id]),
        );
        self.state.world.broadcast_others(
            self.entity_id,
            s2c::PLAYER_INFO_REMOVE,
            encode_player_info_remove(&[self.uuid]),
        );
        if self.state.singleplayer_local && prev == 1 {
            self.state.shutdown_notify.notify_one();
        }
    }
}

struct FramedConnection {
    stream: TcpStream,
    cipher: Option<MinecraftCipher>,
    compression_threshold: Option<usize>,
    max_packet_bytes: usize,
    rate_limit_per_sec: u32,
    rate_window_start: Instant,
    packets_in_window: u32,
}

impl FramedConnection {
    fn new(stream: TcpStream, max_packet_bytes: usize, rate_limit_per_sec: u32) -> Self {
        Self {
            stream,
            cipher: None,
            compression_threshold: None,
            max_packet_bytes: max_packet_bytes.clamp(4096, MAX_WIRE_FRAME_BYTES),
            rate_limit_per_sec,
            rate_window_start: Instant::now(),
            packets_in_window: 0,
        }
    }

    fn enable_encryption(&mut self, secret: &[u8; 16]) {
        self.cipher = Some(MinecraftCipher::new(secret));
    }

    fn set_compression(&mut self, threshold: i32) {
        self.compression_threshold = (threshold >= 0).then_some(threshold as usize);
    }

    async fn read_byte(&mut self) -> Result<Option<u8>, ProtocolError> {
        let mut b = [0u8; 1];
        match self.stream.read_exact(&mut b).await {
            Ok(_) => {
                if let Some(c) = &mut self.cipher {
                    c.decrypt_in_place(&mut b);
                }
                Ok(Some(b[0]))
            }
            Err(e) if e.kind() == std::io::ErrorKind::UnexpectedEof => Ok(None),
            Err(e) => Err(ProtocolError::Io(e)),
        }
    }

    async fn read_packet(&mut self) -> Result<Option<(i32, Vec<u8>)>, ProtocolError> {
        let mut num_read = 0usize;
        let mut frame_len_u32 = 0u32;
        loop {
            let maybe = self.read_byte().await?;
            let Some(byte) = maybe else {
                if num_read == 0 {
                    return Ok(None);
                }
                return Err(ProtocolError::UnexpectedEof {
                    needed: 1,
                    available: 0,
                });
            };
            if num_read >= 5 {
                return Err(ProtocolError::VarIntTooLarge);
            }
            frame_len_u32 |= u32::from(byte & 0x7F) << (7 * num_read);
            num_read += 1;
            if (byte & 0x80) == 0 {
                break;
            }
        }

        let frame_len_i32 = frame_len_u32 as i32;
        if frame_len_i32 < 0 {
            return Err(ProtocolError::NegativeLength(frame_len_i32));
        }
        let frame_len = frame_len_i32 as usize;
        if frame_len > self.max_packet_bytes {
            return Err(ProtocolError::PacketTooLarge {
                len: frame_len,
                max: self.max_packet_bytes,
            });
        }

        if self.rate_limit_per_sec > 0 {
            let now = Instant::now();
            if now.duration_since(self.rate_window_start) >= Duration::from_secs(1) {
                self.rate_window_start = now;
                self.packets_in_window = 0;
            }
            self.packets_in_window += 1;
            if self.packets_in_window > self.rate_limit_per_sec {
                return Err(ProtocolError::PacketTooLarge {
                    len: self.packets_in_window as usize,
                    max: self.rate_limit_per_sec as usize,
                });
            }
        }

        let mut body = vec![0u8; frame_len];
        self.stream.read_exact(&mut body).await?;
        if let Some(c) = &mut self.cipher {
            c.decrypt_in_place(&mut body);
        }
        let decoded = decode_frame_body(&body, self.compression_threshold.is_some())?;
        Ok(Some(decoded))
    }

    async fn send_packet(&mut self, packet_id: i32, payload: &[u8]) -> Result<(), ProtocolError> {
        let mut wire = encode_frame(packet_id, payload, self.compression_threshold)?;
        if let Some(c) = &mut self.cipher {
            c.encrypt_in_place(&mut wire);
        }
        self.stream.write_all(&wire).await?;
        self.stream.flush().await?;
        Ok(())
    }
}

#[derive(Debug, Deserialize)]
struct MojangHasJoinedResponse {
    id: String,
    name: String,
    #[serde(default)]
    properties: Vec<ProfileProperty>,
}

pub async fn handle_client(
    stream: TcpStream,
    peer: SocketAddr,
    state: Arc<SharedServerState>,
) -> Result<()> {
    let _ = stream.set_nodelay(true);
    let mut conn = FramedConnection::new(
        stream,
        state.sky_cfg.performance.max_packet_bytes,
        state.sky_cfg.performance.packet_rate_limit_per_sec,
    );

    let Some((pkt_id, payload)) = conn.read_packet().await? else {
        return Ok(());
    };
    if pkt_id != HandshakeC2s::PACKET_ID {
        bail!("expected Handshake (0x00) from {peer}, got 0x{pkt_id:02X}");
    }
    let mut r = PacketReader::new(&payload);
    let handshake = HandshakeC2s::decode(&mut r)?;
    debug!(
        %peer,
        protocol = handshake.protocol_version,
        intent = ?handshake.intent,
        "received handshake"
    );

    match handshake.intent {
        ClientIntent::Status => handle_status(&mut conn, &state).await,
        ClientIntent::Login | ClientIntent::Transfer => {
            handle_login(&mut conn, peer, &handshake, &state).await
        }
    }
}

async fn handle_status(conn: &mut FramedConnection, state: &SharedServerState) -> Result<()> {
    while let Some((pkt_id, payload)) = conn.read_packet().await? {
        match pkt_id {
            generated_packets::status::serverbound::STATUS_REQUEST => {
                let mut event = StatusPingEvent {
                    description: state.props.motd.clone(),
                    online_players: state.online_players.load(Ordering::Relaxed),
                    max_players: state.props.max_players,
                    protocol_version: sky_protocol::PROTOCOL_VERSION,
                };
                state.plugins.fire_status_ping(&mut event);

                let mut status = ServerStatusJson::new(
                    event.description,
                    event.online_players,
                    event.max_players,
                );
                status.version.protocol = event.protocol_version;
                let encoded = status.encode_packet()?;
                conn.send_packet(
                    generated_packets::status::clientbound::STATUS_RESPONSE,
                    &encoded,
                )
                .await?;
            }
            generated_packets::status::serverbound::PING_REQUEST => {
                let mut r = PacketReader::new(&payload);
                let client_time = r.read_i64()?;
                let mut w = PacketWriter::with_capacity(8);
                w.write_i64(client_time);
                conn.send_packet(
                    generated_packets::status::clientbound::PONG_RESPONSE,
                    w.as_slice(),
                )
                .await?;
                return Ok(());
            }
            other => bail!("unexpected Status packet 0x{other:02X}"),
        }
    }
    Ok(())
}

async fn send_login_disconnect(conn: &mut FramedConnection, msg: impl Into<String>) -> Result<()> {
    let pkt = LoginDisconnectS2c {
        reason_text: msg.into(),
    };
    let bytes = pkt.encode()?;
    conn.send_packet(LoginDisconnectS2c::PACKET_ID, &bytes)
        .await?;
    Ok(())
}

async fn handle_login(
    conn: &mut FramedConnection,
    peer: SocketAddr,
    handshake: &HandshakeC2s,
    state: &SharedServerState,
) -> Result<()> {
    if handshake.protocol_version != sky_protocol::PROTOCOL_VERSION {
        send_login_disconnect(
            conn,
            format!(
                "Incompatible Minecraft version (Solara-Sky expects {} / protocol {})",
                sky_protocol::MINECRAFT_VERSION,
                sky_protocol::PROTOCOL_VERSION
            ),
        )
        .await?;
        return Ok(());
    }

    if state.online_players.load(Ordering::Relaxed) >= state.props.max_players {
        send_login_disconnect(conn, "The server is full!").await?;
        return Ok(());
    }

    let Some((pkt_id, payload)) = conn.read_packet().await? else {
        return Ok(());
    };
    if pkt_id != LoginHelloC2s::PACKET_ID {
        bail!("expected LoginHello (0x00) from {peer}, got 0x{pkt_id:02X}");
    }
    let mut r = PacketReader::new(&payload);
    let hello = LoginHelloC2s::decode(&mut r)?;

    let (uuid, username, properties, effective_ip) = match state.sky_cfg.proxy.mode {
        ProxyMode::Velocity => {
            if state.sky_cfg.proxy.velocity_secret.is_empty() {
                send_login_disconnect(conn, "Velocity forwarding secret is not configured.")
                    .await?;
                return Ok(());
            }
            let tx_id = 1042;
            let query = LoginCustomQueryS2c {
                transaction_id: tx_id,
                channel: VELOCITY_PLAYER_INFO_CHANNEL.into(),
                data: vec![VELOCITY_MAX_SUPPORTED_VERSION],
            };
            conn.send_packet(LoginCustomQueryS2c::PACKET_ID, &query.encode())
                .await?;

            let Some((ans_id, ans_payload)) = conn.read_packet().await? else {
                return Ok(());
            };
            if ans_id != LoginCustomQueryAnswerC2s::PACKET_ID {
                bail!("expected CustomQueryAnswer for Velocity forwarding");
            }
            let mut ar = PacketReader::new(&ans_payload);
            let answer = LoginCustomQueryAnswerC2s::decode(&mut ar)?;
            if answer.transaction_id != tx_id {
                send_login_disconnect(conn, "Mismatched Velocity query transaction ID.").await?;
                return Ok(());
            }
            let Some(raw_info) = answer.data else {
                send_login_disconnect(
                    conn,
                    "Direct connections are disabled — please connect through Velocity.",
                )
                .await?;
                return Ok(());
            };
            match verify_velocity_player_info(
                &raw_info,
                state.sky_cfg.proxy.velocity_secret.as_bytes(),
            ) {
                Ok(vp) => (vp.uuid, vp.username, vp.properties, vp.client_address),
                Err(err) => {
                    warn!(%peer, ?err, "Velocity forwarding verification failed");
                    send_login_disconnect(conn, "Invalid Velocity forwarding signature.").await?;
                    return Ok(());
                }
            }
        }
        ProxyMode::Bungeecord => match parse_bungeecord_address(&handshake.server_address) {
            Ok(bc) => (bc.uuid, hello.username, bc.properties, bc.client_ip),
            Err(_) => {
                send_login_disconnect(
                    conn,
                    "If you wish to use IP forwarding, please enable it in your BungeeCord config as well!",
                )
                .await?;
                return Ok(());
            }
        },
        ProxyMode::None => {
            if state.props.online_mode {
                let Some((priv_key, pub_der)) = &state.rsa_key else {
                    bail!("online-mode active without RSA keypair");
                };
                let mut challenge = [0u8; 4];
                rand::thread_rng().fill_bytes(&mut challenge);

                let enc_req = LoginHelloS2c {
                    server_id: String::new(),
                    public_key_der: pub_der.clone(),
                    verify_token: challenge.to_vec(),
                    should_authenticate: true,
                };
                conn.send_packet(LoginHelloS2c::PACKET_ID, &enc_req.encode())
                    .await?;

                let Some((key_id, key_payload)) = conn.read_packet().await? else {
                    return Ok(());
                };
                if key_id != LoginKeyC2s::PACKET_ID {
                    bail!("expected LoginKeyC2s (0x01), got 0x{key_id:02X}");
                }
                let mut kr = PacketReader::new(&key_payload);
                let key_resp = LoginKeyC2s::decode(&mut kr)?;

                let dec_token = priv_key
                    .decrypt(Pkcs1v15Encrypt, &key_resp.verify_token_encrypted)
                    .context("RSA decrypt verify token")?;
                if dec_token.as_slice() != challenge {
                    send_login_disconnect(conn, "Encryption verify token mismatch.").await?;
                    return Ok(());
                }

                let dec_secret = priv_key
                    .decrypt(Pkcs1v15Encrypt, &key_resp.shared_secret_encrypted)
                    .context("RSA decrypt shared secret")?;
                let Ok(secret_arr): Result<[u8; 16], _> = dec_secret.try_into() else {
                    send_login_disconnect(conn, "Invalid shared secret length.").await?;
                    return Ok(());
                };

                conn.enable_encryption(&secret_arr);

                let server_hash = mojang_server_hash("", &secret_arr, pub_der);
                let resp = state
                    .http
                    .get("https://sessionserver.mojang.com/session/minecraft/hasJoined")
                    .query(&[
                        ("username", hello.username.as_str()),
                        ("serverId", server_hash.as_str()),
                    ])
                    .send()
                    .await
                    .context("query Mojang sessionserver")?;

                if resp.status() != reqwest::StatusCode::OK {
                    send_login_disconnect(
                        conn,
                        "Failed to verify username with Mojang session servers!",
                    )
                    .await?;
                    return Ok(());
                }

                let joined: MojangHasJoinedResponse =
                    resp.json().await.context("parse Mojang hasJoined JSON")?;
                let verified_uuid =
                    Uuid::parse_str(&joined.id).context("parse Mojang player UUID")?;
                (
                    verified_uuid,
                    joined.name,
                    joined.properties,
                    peer.ip().to_string(),
                )
            } else {
                let uid = offline_player_uuid(&hello.username);
                (uid, hello.username, Vec::new(), peer.ip().to_string())
            }
        }
    };

    if state.props.network_compression_threshold >= 0 {
        let comp = LoginCompressionS2c {
            threshold: state.props.network_compression_threshold,
        };
        conn.send_packet(LoginCompressionS2c::PACKET_ID, &comp.encode())
            .await?;
        conn.set_compression(state.props.network_compression_threshold);
    }

    if let Some(ban_msg) = state.acl.ban_reason(&username, uuid) {
        send_login_disconnect(conn, format!("You are banned from this server: {ban_msg}")).await?;
        return Ok(());
    }
    if state.props.white_list && !state.acl.is_whitelisted(&username, uuid) {
        send_login_disconnect(conn, "You are not white-listed on this server!").await?;
        return Ok(());
    }

    let mut pre_login = PlayerPreLoginEvent {
        username: username.clone(),
        uuid,
        cancel_reason: None,
    };
    state.plugins.fire_pre_login(&mut pre_login);
    if let Some(reason) = pre_login.cancel_reason {
        send_login_disconnect(conn, reason).await?;
        return Ok(());
    }

    let session_id = Uuid::new_v4();
    let finished = LoginFinishedS2c {
        uuid,
        username: username.clone(),
        properties: properties.clone(),
        session_id,
    };
    conn.send_packet(LoginFinishedS2c::PACKET_ID, &finished.encode())
        .await?;

    let Some((ack_id, _)) = conn.read_packet().await? else {
        return Ok(());
    };
    if ack_id != generated_packets::login::serverbound::LOGIN_ACKNOWLEDGED {
        bail!("expected LoginAcknowledged (0x03), got 0x{ack_id:02X}");
    }

    info!(username = %username, %uuid, ip = %effective_ip, "player entered Configuration state");
    if !handle_configuration(conn, &username).await? {
        return Ok(());
    }

    handle_play(conn, &username, uuid, properties, state).await
}

async fn handle_configuration(conn: &mut FramedConnection, username: &str) -> Result<bool> {
    use generated_packets::configuration::{clientbound as s2c, serverbound as c2s};

    conn.send_packet(s2c::CUSTOM_PAYLOAD, &encode_brand_payload("solara-sky"))
        .await?;
    conn.send_packet(
        s2c::UPDATE_ENABLED_FEATURES,
        &encode_enabled_features(&["minecraft:vanilla"]),
    )
    .await?;
    let core_pack = KnownPack::vanilla_core();
    conn.send_packet(
        s2c::SELECT_KNOWN_PACKS,
        &encode_select_known_packs(std::slice::from_ref(&core_pack)),
    )
    .await?;

    while let Some((pkt_id, payload)) = conn.read_packet().await? {
        match pkt_id {
            c2s::CLIENT_INFORMATION | c2s::CUSTOM_PAYLOAD | c2s::RESOURCE_PACK => {}
            c2s::KEEP_ALIVE | c2s::PONG => {}
            c2s::SELECT_KNOWN_PACKS => {
                let mut r = PacketReader::new(&payload);
                let client_packs = decode_select_known_packs(&mut r)?;
                if !client_packs.contains(&core_pack) {
                    conn.send_packet(
                        s2c::DISCONNECT,
                        &encode_nbt_disconnect(
                            "Client did not advertise vanilla minecraft:core 26.3 data pack.",
                        ),
                    )
                    .await?;
                    return Ok(false);
                }

                for &(reg_id, entries) in generated_registries::SYNCHRONIZED_REGISTRIES {
                    let reg_bytes = encode_registry_data_known(reg_id, entries);
                    conn.send_packet(s2c::REGISTRY_DATA, &reg_bytes).await?;
                }
                let tags_bytes = encode_update_tags(generated_registries::VANILLA_NETWORK_TAGS);
                conn.send_packet(s2c::UPDATE_TAGS, &tags_bytes).await?;

                conn.send_packet(s2c::FINISH_CONFIGURATION, &[]).await?;
            }
            c2s::FINISH_CONFIGURATION => {
                debug!(%username, "Configuration state completed");
                return Ok(true);
            }
            other => {
                debug!(%username, pkt_id = other, "ignoring unhandled Configuration packet");
            }
        }
    }
    Ok(false)
}

async fn send_chat(conn: &mut FramedConnection, text: &str) -> Result<(), ProtocolError> {
    conn.send_packet(
        generated_packets::play::clientbound::SYSTEM_CHAT,
        &encode_system_chat(text, false),
    )
    .await
}

async fn stream_missing_chunks(
    conn: &mut FramedConnection,
    center: ChunkPos,
    radius: i32,
    loaded_chunks: &mut HashSet<ChunkPos>,
    world: &LiveWorld,
) -> Result<()> {
    use generated_packets::play::clientbound as s2c;
    conn.send_packet(
        s2c::SET_CHUNK_CACHE_CENTER,
        &encode_set_chunk_cache_center(center.x, center.z),
    )
    .await?;

    let mut needed = Vec::new();
    for cz in (center.z - radius)..=(center.z + radius) {
        for cx in (center.x - radius)..=(center.x + radius) {
            let pos = ChunkPos { x: cx, z: cz };
            if loaded_chunks.insert(pos) {
                needed.push(pos);
            }
        }
    }

    if !needed.is_empty() {
        let packets = world.get_or_generate_chunk_packets_batch(&needed).await?;
        for (_pos, pkt) in packets {
            conn.send_packet(s2c::LEVEL_CHUNK_WITH_LIGHT, &pkt).await?;
        }
    }
    Ok(())
}

const fn to_harvest_tool(cat: ToolCategory) -> HarvestTool {
    match cat {
        ToolCategory::None => HarvestTool::None,
        ToolCategory::Pickaxe => HarvestTool::Pickaxe,
        ToolCategory::Axe => HarvestTool::Axe,
        ToolCategory::Shovel => HarvestTool::Shovel,
        ToolCategory::Hoe => HarvestTool::Hoe,
        ToolCategory::Sword => HarvestTool::Sword,
        ToolCategory::Shears => HarvestTool::Shears,
    }
}

const fn to_harvest_tier(tier: ToolTier) -> HarvestTier {
    match tier {
        ToolTier::None => HarvestTier::None,
        ToolTier::WoodOrGold => HarvestTier::WoodOrGold,
        ToolTier::Stone => HarvestTier::Stone,
        ToolTier::Iron => HarvestTier::Iron,
        ToolTier::Diamond => HarvestTier::Diamond,
        ToolTier::Netherite => HarvestTier::Netherite,
    }
}

fn to_slot_display(allowed: &[u32]) -> SlotDisplay {
    match allowed.len() {
        0 => SlotDisplay::Empty,
        1 => SlotDisplay::Item(allowed[0]),
        _ => SlotDisplay::Composite(
            allowed
                .iter()
                .take(8)
                .map(|&id| SlotDisplay::Item(id))
                .collect(),
        ),
    }
}

fn to_recipe_display(r: &sky_inventory::RuntimeRecipe) -> Option<RecipeDisplay> {
    let result = SlotDisplay::Item(r.result.item_id);
    match &r.kind {
        sky_inventory::RuntimeRecipeKind::CraftingShaped {
            width,
            height,
            slots,
        } => Some(RecipeDisplay::CraftingShaped {
            width: *width,
            height: *height,
            ingredients: slots.iter().map(|s| to_slot_display(s)).collect(),
            result,
            crafting_station: SlotDisplay::Item(sky_data::generated_items::id::CRAFTING_TABLE),
        }),
        sky_inventory::RuntimeRecipeKind::CraftingShapeless { ingredients } => {
            Some(RecipeDisplay::CraftingShapeless {
                ingredients: ingredients.iter().map(|s| to_slot_display(s)).collect(),
                result,
                crafting_station: SlotDisplay::Item(sky_data::generated_items::id::CRAFTING_TABLE),
            })
        }
        sky_inventory::RuntimeRecipeKind::Smelting {
            station,
            ingredient,
            cooking_ticks,
            experience,
        } => {
            let station_item = match station {
                sky_inventory::SmeltStationKind::Blasting => {
                    sky_data::generated_items::id::BLAST_FURNACE
                }
                sky_inventory::SmeltStationKind::Smoking => sky_data::generated_items::id::SMOKER,
                sky_inventory::SmeltStationKind::Campfire => {
                    sky_data::generated_items::id::CAMPFIRE
                }
                sky_inventory::SmeltStationKind::Furnace => sky_data::generated_items::id::FURNACE,
            };
            Some(RecipeDisplay::Furnace {
                ingredient: to_slot_display(ingredient),
                fuel: SlotDisplay::AnyFuel,
                result,
                crafting_station: SlotDisplay::Item(station_item),
                duration: *cooking_ticks as i32,
                experience: *experience,
            })
        }
        sky_inventory::RuntimeRecipeKind::Stonecutting { .. } => None,
    }
}

fn build_recipe_book_add_entries() -> Vec<RecipeBookAddEntry> {
    let fallback = sky_inventory::RuntimeDataPack::builtin_fallback();
    let dp = sky_inventory::datapack::active_datapack().unwrap_or(&fallback);
    dp.recipes
        .iter()
        .filter_map(|r| {
            let display = to_recipe_display(r)?;
            Some(RecipeBookAddEntry {
                id: r.id,
                display,
                group: None,
                category_id: r.category_id,
                flags: 0x03, // notification | highlight
            })
        })
        .collect()
}

fn recipe_display_by_id(recipe_id: u32) -> Option<RecipeDisplay> {
    let fallback = sky_inventory::RuntimeDataPack::builtin_fallback();
    let dp = sky_inventory::datapack::active_datapack().unwrap_or(&fallback);
    dp.recipe_by_id(recipe_id).and_then(to_recipe_display)
}

fn spawn_and_broadcast_xp_orb(state: &SharedServerState, pos: [f64; 3], xp_value: i32) {
    use generated_packets::play::clientbound as s2c;
    if xp_value <= 0 {
        return;
    }
    let orb_eid = state.next_entity_id.fetch_add(1, Ordering::Relaxed);
    let orb = state.world.spawn_xp_orb(orb_eid, pos, xp_value);
    state.world.broadcast_all(
        s2c::ADD_ENTITY,
        encode_add_entity(
            orb.entity_id,
            orb.uuid,
            WorldXpOrb::PROTOCOL_ENTITY_TYPE,
            orb.position,
            0.0,
            0.0,
        ),
    );
    state.world.broadcast_all(
        s2c::SET_ENTITY_DATA,
        encode_experience_orb_metadata(orb.entity_id, orb.xp_value),
    );
}

async fn sync_player_inventory(conn: &mut FramedConnection, inv: &PlayerInventory) -> Result<()> {
    use generated_packets::play::clientbound as s2c;
    for (slot_idx, st) in inv.main.iter().enumerate() {
        conn.send_packet(
            s2c::SET_PLAYER_INVENTORY,
            &encode_set_player_inventory_slot_full(slot_idx, to_wire_item(st)),
        )
        .await?;
    }
    for (armor_idx, ast) in inv.armor.iter().enumerate() {
        conn.send_packet(
            s2c::SET_PLAYER_INVENTORY,
            &encode_set_player_inventory_slot_full(36 + armor_idx, to_wire_item(ast)),
        )
        .await?;
    }
    Ok(())
}

#[allow(clippy::too_many_arguments)]
async fn execute_command(
    cmd_line: &str,
    conn: &mut FramedConnection,
    sender_username: &str,
    sender_uuid: Uuid,
    entity_id: i32,
    player_pos: &mut [f64; 3],
    game_mode: &mut GameMode,
    next_tp_id: &mut i32,
    state: &SharedServerState,
) -> Result<()> {
    use generated_packets::play::clientbound as s2c;

    let parts: Vec<&str> = cmd_line
        .trim()
        .trim_start_matches('/')
        .split_whitespace()
        .collect();
    let Some(&cmd) = parts.first() else {
        return Ok(());
    };
    let lower_cmd = cmd.to_ascii_lowercase();
    let is_op =
        state.acl.is_op(sender_username) || (!state.props.online_mode && !state.acl.has_any_ops());

    // 1. Give registered SkyPlugins first chance to handle or extend commands!
    let mut plugin_cmd = CommandEvent {
        sender_username: sender_username.to_owned(),
        sender_uuid,
        is_op,
        command: lower_cmd.clone(),
        args: parts[1..].iter().map(|&s| s.to_owned()).collect(),
        response_lines: Vec::new(),
        handled: false,
    };
    state.plugins.fire_command(&mut plugin_cmd);
    for line in &plugin_cmd.response_lines {
        send_chat(conn, line).await?;
    }
    if plugin_cmd.handled {
        return Ok(());
    }

    match lower_cmd.as_str() {
        "help" => {
            send_chat(
                conn,
                "Solara-Sky commands: /help, /rules, /guide, /recipes, /craft, /inv, /time, /weather, /difficulty, /list, /tps, /plugins, /seed, /gamemode, /tp, /setblock, /heal, /feed, /kill, /spawnmob, /give, /clear, /save",
            )
            .await?;
        }
        "heal" => {
            if let Some(v) = state.world.mutate_player(entity_id, |p| {
                p.vitals.heal_full();
                p.vitals
            }) {
                conn.send_packet(
                    s2c::SET_HEALTH,
                    &encode_set_health(v.health, v.food, v.saturation),
                )
                .await?;
                send_chat(conn, "Restored health to 20.0 HP.").await?;
            }
        }
        "feed" => {
            if let Some(v) = state.world.mutate_player(entity_id, |p| {
                p.vitals.feed_full();
                p.vitals
            }) {
                conn.send_packet(
                    s2c::SET_HEALTH,
                    &encode_set_health(v.health, v.food, v.saturation),
                )
                .await?;
                send_chat(conn, "Restored hunger to 20.").await?;
            }
        }
        "kill" => {
            let (target_eid, target_name) = match parts.get(1) {
                None | Some(&"@s") => (entity_id, sender_username.to_owned()),
                Some(&name) if name.eq_ignore_ascii_case(sender_username) => {
                    (entity_id, sender_username.to_owned())
                }
                Some(&name) => {
                    if !is_op {
                        send_chat(conn, "You do not have operator permission.").await?;
                        return Ok(());
                    }
                    let Some(found) = state.world.find_player_by_name(name) else {
                        send_chat(conn, &format!("Player '{name}' is not online.")).await?;
                        return Ok(());
                    };
                    (found.0, found.1)
                }
            };
            if let Some(v) = state.world.mutate_player(target_eid, |p| {
                p.vitals.health = 0.0;
                p.vitals
            }) {
                let pkt = encode_set_health(0.0, v.food, 0.0);
                if target_eid == entity_id {
                    conn.send_packet(s2c::SET_HEALTH, &pkt).await?;
                } else {
                    state.world.send_to_player(target_eid, s2c::SET_HEALTH, pkt);
                }
                state.world.broadcast_all(
                    s2c::SYSTEM_CHAT,
                    encode_system_chat(&format!("{target_name} fell out of the world"), false),
                );
            }
        }
        "spawnmob" | "summon" => {
            let Some(&kind_str) = parts.get(1) else {
                send_chat(
                    conn,
                    "Usage: /spawnmob <pig|cow|sheep|chicken|horse|donkey|mule|zombie|skeleton|spider|creeper>",
                )
                .await?;
                return Ok(());
            };
            let Some(kind) = MobKind::from_name(kind_str) else {
                send_chat(
                    conn,
                    "Supported mobs: pig, cow, sheep, chicken, horse, donkey, mule, zombie, skeleton, spider, creeper",
                )
                .await?;
                return Ok(());
            };
            let mob_id = state.next_entity_id.fetch_add(1, Ordering::Relaxed);
            let spawn_at = [player_pos[0] + 2.0, player_pos[1], player_pos[2] + 2.0];
            let mob = state.world.spawn_mob(mob_id, kind, spawn_at);
            state.world.broadcast_all(
                s2c::ADD_ENTITY,
                encode_add_entity(
                    mob.entity_id,
                    mob.uuid,
                    mob.kind.protocol_entity_type(),
                    mob.position,
                    mob.yaw_deg,
                    0.0,
                ),
            );
            if mob.kind.is_equine() {
                state.world.broadcast_all(
                    s2c::SET_ENTITY_DATA,
                    encode_horse_metadata(
                        mob.entity_id,
                        mob.is_baby,
                        mob.tamed,
                        (mob.kind == MobKind::Horse).then_some(mob.horse_variant),
                        mob.kind.is_chested_equine().then_some(mob.has_chest),
                    ),
                );
            }
            send_chat(
                conn,
                &format!(
                    "Spawned {:?} (#{}) at ({:.1}, {:.1}, {:.1}).",
                    kind, mob.entity_id, spawn_at[0], spawn_at[1], spawn_at[2]
                ),
            )
            .await?;
        }
        "give" => {
            let Some(&first) = parts.get(1) else {
                send_chat(
                    conn,
                    "Usage: /give [player] <item> [potion_type_or_count] [count]",
                )
                .await?;
                return Ok(());
            };
            let (target_eid, target_name, item_idx) =
                if ItemStack::from_key(first, 1).is_none() && parts.get(2).is_some() {
                    if first == "@s" || first.eq_ignore_ascii_case(sender_username) {
                        (entity_id, sender_username.to_owned(), 2usize)
                    } else {
                        if !is_op {
                            send_chat(conn, "You do not have operator permission.").await?;
                            return Ok(());
                        }
                        let Some(found) = state.world.find_player_by_name(first) else {
                            send_chat(conn, &format!("Player '{first}' is not online.")).await?;
                            return Ok(());
                        };
                        (found.0, found.1, 2usize)
                    }
                } else {
                    (entity_id, sender_username.to_owned(), 1usize)
                };
            let item_name = parts[item_idx];
            let next_arg = parts.get(item_idx + 1).copied();
            let (potion_opt, count_idx) = if let Some(arg) = next_arg
                && let Some(pid) = potion_id_from_name(arg)
                && matches!(
                    item_name.trim_start_matches("minecraft:"),
                    "potion" | "splash_potion" | "lingering_potion" | "tipped_arrow"
                ) {
                (Some(pid), item_idx + 2)
            } else {
                (None, item_idx + 1)
            };
            let count: u8 = parts
                .get(count_idx)
                .and_then(|s| s.parse().ok())
                .unwrap_or(1)
                .clamp(1, 64);
            if let Some(mut stack) = ItemStack::from_key(item_name, count) {
                if let Some(pid) = potion_opt {
                    stack = ItemStack::with_potion(stack.item_id, count, pid);
                } else if stack.is_potion_bottle() {
                    stack = ItemStack::with_potion(stack.item_id, 1, 0);
                }
                if let Some(inv) = state.world.mutate_player(target_eid, |p| {
                    let _ = p.inventory.insert(stack);
                    p.inventory.clone()
                }) {
                    if target_eid == entity_id {
                        sync_player_inventory(conn, &inv).await?;
                    } else {
                        for (slot_idx, st) in inv.main.iter().enumerate() {
                            state.world.send_to_player(
                                target_eid,
                                s2c::SET_PLAYER_INVENTORY,
                                encode_set_player_inventory_slot_full(slot_idx, to_wire_item(st)),
                            );
                        }
                    }
                }
                let pot_label = potion_opt
                    .map(|p| format!(" ({})", potion_name(p)))
                    .unwrap_or_default();
                send_chat(
                    conn,
                    &format!("Gave {count}x {item_name}{pot_label} to {target_name}."),
                )
                .await?;
            } else {
                send_chat(conn, &format!("Unknown item '{item_name}'.")).await?;
            }
        }
        "enchant" => {
            if !state.acl.is_op(sender_username) {
                send_chat(conn, "You do not have permission to use /enchant.").await?;
                return Ok(());
            }
            let Some(&ench_arg) = parts.get(1) else {
                send_chat(
                    conn,
                    "Usage: /enchant <efficiency|fortune|silk_touch|unbreaking|mending|sharpness|protection|power|feather_falling> [level]",
                )
                .await?;
                return Ok(());
            };
            let Some(eid) = sky_inventory::enchantment_from_name(ench_arg) else {
                send_chat(conn, &format!("Unknown enchantment '{ench_arg}'.")).await?;
                return Ok(());
            };
            let max_l = sky_inventory::enchantment_max_level(eid);
            let lvl: u8 = parts
                .get(2)
                .and_then(|s| s.parse().ok())
                .unwrap_or(1)
                .clamp(1, max_l);
            let applied = state.world.mutate_player(entity_id, |p| {
                let slot = p.inventory.selected_hotbar.min(8);
                let held = &mut p.inventory.main[slot];
                if held.is_empty() {
                    return None;
                }
                if held.item_id == item_id::BOOK {
                    *held = ItemStack::new(item_id::ENCHANTED_BOOK, 1);
                }
                held.add_enchantment(eid, lvl);
                Some((slot, *held))
            });
            if let Some(Some((slot, st))) = applied {
                conn.send_packet(
                    s2c::SET_PLAYER_INVENTORY,
                    &encode_set_player_inventory_slot_full(slot, to_wire_item(&st)),
                )
                .await?;
                send_chat(
                    conn,
                    &format!(
                        "Applied {} {} to held item.",
                        sky_inventory::enchantment_name(eid),
                        lvl
                    ),
                )
                .await?;
            } else {
                send_chat(conn, "Hold an item in your main hand to enchant it.").await?;
            }
        }
        "clear" => {
            if let Some(inv) = state.world.mutate_player(entity_id, |p| {
                p.inventory.clear();
                p.inventory.clone()
            }) {
                sync_player_inventory(conn, &inv).await?;
            }
            send_chat(conn, "Cleared player inventory.").await?;
        }
        "craft" => {
            let Some(&recipe_name) = parts.get(1) else {
                send_chat(conn, "Usage: /craft <recipe> (see /recipes)").await?;
                return Ok(());
            };
            let res = state
                .world
                .mutate_player(entity_id, |p| {
                    p.inventory
                        .craft_recipe(recipe_name)
                        .map(|out| (out, p.inventory.clone()))
                })
                .unwrap_or(Err("Player not found."));
            match res {
                Ok((crafted, inv)) => {
                    sync_player_inventory(conn, &inv).await?;
                    send_chat(
                        conn,
                        &format!(
                            "Crafted {}x {}!",
                            crafted.count,
                            crafted.key().unwrap_or(recipe_name)
                        ),
                    )
                    .await?;
                }
                Err(msg) => {
                    send_chat(conn, msg).await?;
                }
            }
        }
        "recipes" => {
            let names: Vec<&str> = CORE_RECIPES.iter().map(|r| r.name).collect();
            send_chat(
                conn,
                &format!("Craftable ({}): {}", names.len(), names.join(", ")),
            )
            .await?;
        }
        "inv" | "inventory" => {
            if let Some(summary) = state.world.mutate_player(entity_id, |p| {
                let items: Vec<String> = p
                    .inventory
                    .main
                    .iter()
                    .enumerate()
                    .filter(|(_, s)| !s.is_empty())
                    .map(|(idx, s)| {
                        let short = s
                            .key()
                            .unwrap_or("unknown")
                            .trim_start_matches("minecraft:");
                        format!("[{idx}] {}x {short}", s.count)
                    })
                    .collect();
                let armor_pts = p.inventory.total_armor_points();
                if items.is_empty() {
                    format!("Inventory is empty (Armor: {armor_pts}/20).")
                } else {
                    format!("Armor: {armor_pts}/20 | Inventory: {}", items.join(", "))
                }
            }) {
                send_chat(conn, &summary).await?;
            }
        }
        "xp" | "experience" => {
            let pts: i32 = parts
                .get(1)
                .and_then(|s| s.parse().ok())
                .unwrap_or(15)
                .clamp(1, 10_000);
            if let Some((vitals, leveled)) = state.world.grant_player_xp(entity_id, pts) {
                conn.send_packet(
                    s2c::SET_EXPERIENCE,
                    &encode_set_experience(vitals.xp_progress, vitals.xp_level, vitals.total_xp),
                )
                .await?;
                let lvl_note = if leveled { " (LEVEL UP!)" } else { "" };
                send_chat(
                    conn,
                    &format!(
                        "Granted +{pts} XP -> Level {} (Total: {} XP){lvl_note}",
                        vitals.xp_level, vitals.total_xp
                    ),
                )
                .await?;
            }
        }
        "effect" => {
            let Some(&eff_name) = parts.get(1) else {
                send_chat(
                    conn,
                    "Usage: /effect <effect_name|clear> [seconds] [amplifier]",
                )
                .await?;
                return Ok(());
            };
            if eff_name.eq_ignore_ascii_case("clear") {
                if let Some((removed, meta)) = state.world.mutate_player(entity_id, |p| {
                    let rem = p.effects.clear();
                    p.vitals.max_health = 20.0;
                    p.vitals.absorption = 0.0;
                    let m = (
                        p.vitals.fire_ticks > 0,
                        p.sneaking,
                        p.sprinting,
                        p.vitals.air_supply,
                    );
                    (rem, m)
                }) {
                    for eid in &removed {
                        conn.send_packet(
                            s2c::REMOVE_MOB_EFFECT,
                            &encode_remove_mob_effect(entity_id, *eid),
                        )
                        .await?;
                    }
                    state.world.broadcast_all(
                        s2c::SET_ENTITY_DATA,
                        encode_entity_metadata_with_effects(
                            entity_id, meta.0, meta.1, meta.2, false, false, meta.3,
                        ),
                    );
                    send_chat(conn, &format!("Cleared {} status effects.", removed.len())).await?;
                }
                return Ok(());
            }
            let Some(eid) = effect_id_from_name(eff_name) else {
                send_chat(
                    conn,
                    "Unknown effect (all 40 MC 26.3 effects supported, e.g. speed, haste, poison, wither, slow_falling, clear).",
                )
                .await?;
                return Ok(());
            };
            let secs: i32 = parts
                .get(2)
                .and_then(|s| s.parse().ok())
                .unwrap_or(30)
                .clamp(1, 3600);
            let amp: u8 = parts
                .get(3)
                .and_then(|s| s.parse().ok())
                .unwrap_or(0)
                .clamp(0, 9);
            let ticks = secs * 20;
            if is_instantaneous(eid) {
                if let Some(vitals) = state.world.mutate_player(entity_id, |p| {
                    match eid {
                        effect_id::INSTANT_HEALTH => {
                            let hp = 4.0 * (1 << amp.min(3)) as f32;
                            p.vitals.heal_amount(hp);
                        }
                        effect_id::INSTANT_DAMAGE => {
                            let dmg = 6.0 * (1 << amp.min(3)) as f32;
                            p.vitals.apply_damage_with_armor(dmg, 0);
                        }
                        effect_id::SATURATION => {
                            let food = i32::from(amp) + 1;
                            p.vitals.food = (p.vitals.food + food).min(20);
                            p.vitals.saturation = (p.vitals.saturation + (food as f32) * 2.0)
                                .min(p.vitals.food as f32);
                        }
                        _ => {}
                    }
                    p.vitals
                }) {
                    conn.send_packet(
                        s2c::SET_HEALTH,
                        &encode_set_health(vitals.health, vitals.food, vitals.saturation),
                    )
                    .await?;
                }
                send_chat(conn, &format!("Triggered instant {}.", effect_name(eid))).await?;
            } else {
                if let Some((on_fire, sneak, sprint, inv, glow, air)) =
                    state.world.mutate_player(entity_id, |p| {
                        p.effects.apply(eid, amp, ticks);
                        if eid == effect_id::ABSORPTION {
                            p.vitals.absorption = p.vitals.absorption.max(4.0 * f32::from(amp + 1));
                        } else if eid == effect_id::HEALTH_BOOST {
                            p.vitals.max_health = 20.0 + p.effects.health_boost_bonus();
                        }
                        (
                            p.vitals.fire_ticks > 0,
                            p.sneaking,
                            p.sprinting,
                            p.effects.has_invisibility(),
                            p.effects.has_glowing(),
                            p.vitals.air_supply,
                        )
                    })
                    && (eid == effect_id::INVISIBILITY || eid == effect_id::GLOWING)
                {
                    state.world.broadcast_all(
                        s2c::SET_ENTITY_DATA,
                        encode_entity_metadata_with_effects(
                            entity_id, on_fire, sneak, sprint, inv, glow, air,
                        ),
                    );
                }
                conn.send_packet(
                    s2c::UPDATE_MOB_EFFECT,
                    &encode_update_mob_effect(entity_id, eid, amp, ticks),
                )
                .await?;
                send_chat(
                    conn,
                    &format!("Applied {} {} for {secs}s.", effect_name(eid), amp + 1),
                )
                .await?;
            }
        }
        "time" => {
            let token = match (parts.get(1).copied(), parts.get(2).copied()) {
                (Some("set"), Some(val)) => Some(val),
                (Some(val), _) => Some(val),
                _ => None,
            };
            let Some(val) = token else {
                let (_, day_t) = state.world.clock_snapshot();
                send_chat(
                    conn,
                    &format!("Day time: {day_t} ticks. Usage: /time <day|noon|sunset|night|ticks>"),
                )
                .await?;
                return Ok(());
            };
            let parsed_ticks = match val.to_ascii_lowercase().as_str() {
                "day" | "morning" => Some(1_000i64),
                "noon" | "midday" => Some(6_000),
                "sunset" | "dusk" => Some(12_500),
                "night" | "midnight" => Some(18_000),
                other => other.parse::<i64>().ok(),
            };
            if let Some(ticks) = parsed_ticks {
                let (gt, dt) = state.world.set_day_time(ticks);
                state
                    .world
                    .broadcast_all(s2c::SET_TIME, encode_set_time_26_3(gt, dt, 1.0));
                send_chat(conn, &format!("Set Overworld time to {dt} ticks.")).await?;
            } else {
                send_chat(conn, "Usage: /time <day|noon|sunset|night|ticks>").await?;
            }
        }
        "weather" => {
            let Some(&mode) = parts.get(1) else {
                let cur = if state.world.is_raining() {
                    "rain"
                } else {
                    "clear"
                };
                send_chat(
                    conn,
                    &format!("Current weather: {cur}. Usage: /weather <clear|rain|thunder>"),
                )
                .await?;
                return Ok(());
            };
            match mode.to_ascii_lowercase().as_str() {
                "clear" | "sun" => {
                    state.world.set_raining(false);
                    state
                        .world
                        .broadcast_all(s2c::GAME_EVENT, encode_game_event(2, 0.0));
                    state
                        .world
                        .broadcast_all(s2c::GAME_EVENT, encode_game_event(7, 0.0));
                    send_chat(conn, "Changing to clear sky.").await?;
                }
                "rain" | "thunder" | "storm" => {
                    state.world.set_raining(true);
                    state
                        .world
                        .broadcast_all(s2c::GAME_EVENT, encode_game_event(1, 0.0));
                    state
                        .world
                        .broadcast_all(s2c::GAME_EVENT, encode_game_event(7, 1.0));
                    send_chat(conn, "Changing to rain.").await?;
                }
                _ => {
                    send_chat(conn, "Usage: /weather <clear|rain|thunder>").await?;
                }
            }
        }
        "tps" | "mspt" => {
            let r = state.profiler.snapshot();
            send_chat(
                conn,
                &format!(
                    "Solara-Sky TPS (5s/1m): {:.1}/{:.1} | MSPT (last/avg/p95): {:.2}/{:.2}/{:.2} ms | FoliaRegions: {} | Chunks: {} | Cores: {} | Tick: #{}",
                    r.tps_5s,
                    r.tps_1m,
                    r.last_mspt,
                    r.avg_mspt_5s,
                    r.p95_mspt_5s,
                    r.active_regions,
                    r.loaded_chunks,
                    r.worker_threads,
                    r.tick_number
                ),
            )
            .await?;
        }
        "plugins" | "pl" => {
            let metas = state.plugins.plugin_metas();
            let summary = if metas.is_empty() {
                "none".to_owned()
            } else {
                metas
                    .iter()
                    .map(|m| format!("{} v{}", m.name, m.version))
                    .collect::<Vec<_>>()
                    .join(", ")
            };
            send_chat(conn, &format!("Plugins ({}): {summary}", metas.len())).await?;
        }
        "seed" => {
            send_chat(conn, &format!("Seed: [{}]", state.world.seed() as i64)).await?;
        }
        "difficulty" => {
            if let Some(&arg) = parts.get(1) {
                if !is_op {
                    send_chat(conn, "You do not have operator permission.").await?;
                    return Ok(());
                }
                let Some(diff) = Difficulty::parse(arg) else {
                    send_chat(conn, "Usage: /difficulty <peaceful|easy|normal|hard>").await?;
                    return Ok(());
                };
                state.world.set_difficulty(diff);
                state.world.broadcast_all(
                    s2c::CHANGE_DIFFICULTY,
                    encode_change_difficulty(diff, false),
                );
                let msg = format!("The difficulty has been set to {}.", diff.as_str());
                send_chat(conn, &msg).await?;
            } else {
                let msg = format!("The difficulty is {}.", state.world.difficulty().as_str());
                send_chat(conn, &msg).await?;
            }
        }
        "list" => {
            let names = state.world.online_usernames();
            send_chat(
                conn,
                &format!(
                    "Online ({}/{}): {}",
                    names.len(),
                    state.props.max_players,
                    names.join(", ")
                ),
            )
            .await?;
        }
        "op" => {
            if !is_op {
                send_chat(conn, "You do not have operator permission.").await?;
                return Ok(());
            }
            let Some(&target) = parts.get(1) else {
                send_chat(conn, "Usage: /op <player>").await?;
                return Ok(());
            };
            let uid = state
                .world
                .find_online_player(target)
                .map_or_else(|| offline_player_uuid(target), |p| p.uuid);
            state.acl.grant_op(target, uid)?;
            send_chat(conn, &format!("Made {target} a server operator.")).await?;
        }
        "deop" => {
            if !is_op {
                send_chat(conn, "You do not have operator permission.").await?;
                return Ok(());
            }
            let Some(&target) = parts.get(1) else {
                send_chat(conn, "Usage: /deop <player>").await?;
                return Ok(());
            };
            if state.acl.revoke_op(target)? {
                send_chat(conn, &format!("Made {target} no longer a server operator.")).await?;
            } else {
                send_chat(conn, &format!("{target} is not an operator.")).await?;
            }
        }
        "kick" => {
            if !is_op {
                send_chat(conn, "You do not have operator permission.").await?;
                return Ok(());
            }
            let Some(&target) = parts.get(1) else {
                send_chat(conn, "Usage: /kick <player> [reason]").await?;
                return Ok(());
            };
            let reason = if parts.len() > 2 {
                parts[2..].join(" ")
            } else {
                "Kicked by an operator.".to_owned()
            };
            state.world.kick_player(target, &reason);
            send_chat(conn, &format!("Kicked {target}: {reason}")).await?;
        }
        "ban" => {
            if !is_op {
                send_chat(conn, "You do not have operator permission.").await?;
                return Ok(());
            }
            let Some(&target) = parts.get(1) else {
                send_chat(conn, "Usage: /ban <player> [reason]").await?;
                return Ok(());
            };
            let reason = if parts.len() > 2 {
                parts[2..].join(" ")
            } else {
                "Banned by an operator.".to_owned()
            };
            let uid = state
                .world
                .find_online_player(target)
                .map_or_else(|| offline_player_uuid(target), |p| p.uuid);
            state.acl.ban_player(target, uid, &reason)?;
            state.world.kick_player(target, format!("Banned: {reason}"));
            send_chat(conn, &format!("Banned {target}: {reason}")).await?;
        }
        "pardon" => {
            if !is_op {
                send_chat(conn, "You do not have operator permission.").await?;
                return Ok(());
            }
            let Some(&target) = parts.get(1) else {
                send_chat(conn, "Usage: /pardon <player>").await?;
                return Ok(());
            };
            if state.acl.pardon_player(target)? {
                send_chat(conn, &format!("Unbanned {target}.")).await?;
            } else {
                send_chat(conn, &format!("{target} was not banned.")).await?;
            }
        }
        "whitelist" => {
            if !is_op {
                send_chat(conn, "You do not have operator permission.").await?;
                return Ok(());
            }
            if parts.len() < 3 {
                send_chat(conn, "Usage: /whitelist <add|remove> <player>").await?;
                return Ok(());
            }
            let target = parts[2];
            match parts[1].to_ascii_lowercase().as_str() {
                "add" => {
                    let uid = state
                        .world
                        .find_online_player(target)
                        .map_or_else(|| offline_player_uuid(target), |p| p.uuid);
                    state.acl.add_whitelist(target, uid)?;
                    send_chat(conn, &format!("Added {target} to the whitelist.")).await?;
                }
                "remove" => {
                    state.acl.remove_whitelist(target)?;
                    send_chat(conn, &format!("Removed {target} from the whitelist.")).await?;
                }
                _ => send_chat(conn, "Usage: /whitelist <add|remove> <player>").await?,
            }
        }
        "gamemode" | "gm" => {
            let Some(&arg) = parts.get(1) else {
                send_chat(
                    conn,
                    "Usage: /gamemode <survival|creative|adventure|spectator> [player]",
                )
                .await?;
                return Ok(());
            };
            let Some(new_mode) = GameMode::parse(arg) else {
                send_chat(
                    conn,
                    "Usage: /gamemode <survival|creative|adventure|spectator> [player]",
                )
                .await?;
                return Ok(());
            };
            let (target_eid, target_name) = match parts.get(2) {
                None | Some(&"@s") => (entity_id, sender_username.to_owned()),
                Some(&name) if name.eq_ignore_ascii_case(sender_username) => {
                    (entity_id, sender_username.to_owned())
                }
                Some(&name) => {
                    if !is_op {
                        send_chat(conn, "You do not have operator permission.").await?;
                        return Ok(());
                    }
                    let Some(found) = state.world.find_player_by_name(name) else {
                        send_chat(conn, &format!("Player '{name}' is not online.")).await?;
                        return Ok(());
                    };
                    (found.0, found.1)
                }
            };
            state.world.update_player_gamemode(target_eid, new_mode);
            let pkt = encode_game_event(GAME_EVENT_CHANGE_GAME_MODE, (new_mode as u8) as f32);
            if target_eid == entity_id {
                *game_mode = new_mode;
                conn.send_packet(s2c::GAME_EVENT, &pkt).await?;
                send_chat(conn, &format!("Set game mode to {new_mode:?}.")).await?;
            } else {
                state.world.send_to_player(target_eid, s2c::GAME_EVENT, pkt);
                send_chat(
                    conn,
                    &format!("Set {target_name}'s game mode to {new_mode:?}."),
                )
                .await?;
            }
        }
        "tp" => {
            if parts.len() == 2 {
                let Some(dest) = state.world.find_player_by_name(parts[1]) else {
                    send_chat(conn, &format!("Player '{}' is not online.", parts[1])).await?;
                    return Ok(());
                };
                *player_pos = dest.2;
                state
                    .world
                    .update_player_transform(entity_id, *player_pos, 0.0, 0.0);
                *next_tp_id += 1;
                conn.send_packet(
                    s2c::PLAYER_POSITION,
                    &encode_player_position(*next_tp_id, *player_pos, 0.0, 0.0),
                )
                .await?;
                state.world.broadcast_others(
                    entity_id,
                    s2c::TELEPORT_ENTITY,
                    encode_teleport_entity(entity_id, *player_pos, 0.0, 0.0, false),
                );
                send_chat(conn, &format!("Teleported to {}.", dest.1)).await?;
            } else if parts.len() == 3 {
                if !is_op && !parts[1].eq_ignore_ascii_case(sender_username) && parts[1] != "@s" {
                    send_chat(conn, "You do not have operator permission.").await?;
                    return Ok(());
                }
                let is_self = parts[1] == "@s" || parts[1].eq_ignore_ascii_case(sender_username);
                let (src_eid, src_name) = if is_self {
                    (entity_id, sender_username.to_owned())
                } else if let Some(found) = state.world.find_player_by_name(parts[1]) {
                    (found.0, found.1)
                } else {
                    send_chat(conn, &format!("Player '{}' is not online.", parts[1])).await?;
                    return Ok(());
                };
                let Some(dest) = state.world.find_player_by_name(parts[2]) else {
                    send_chat(conn, &format!("Player '{}' is not online.", parts[2])).await?;
                    return Ok(());
                };
                state
                    .world
                    .update_player_transform(src_eid, dest.2, 0.0, 0.0);
                *next_tp_id += 1;
                let pos_pkt = encode_player_position(*next_tp_id, dest.2, 0.0, 0.0);
                if src_eid == entity_id {
                    *player_pos = dest.2;
                    conn.send_packet(s2c::PLAYER_POSITION, &pos_pkt).await?;
                } else {
                    state
                        .world
                        .send_to_player(src_eid, s2c::PLAYER_POSITION, pos_pkt);
                }
                state.world.broadcast_others(
                    src_eid,
                    s2c::TELEPORT_ENTITY,
                    encode_teleport_entity(src_eid, dest.2, 0.0, 0.0, false),
                );
                send_chat(conn, &format!("Teleported {src_name} to {}.", dest.1)).await?;
            } else if parts.len() == 4 {
                if let (Ok(x), Ok(y), Ok(z)) = (
                    parts[1].parse::<f64>(),
                    parts[2].parse::<f64>(),
                    parts[3].parse::<f64>(),
                ) {
                    *player_pos = [x, y, z];
                    state
                        .world
                        .update_player_transform(entity_id, *player_pos, 0.0, 0.0);
                    *next_tp_id += 1;
                    conn.send_packet(
                        s2c::PLAYER_POSITION,
                        &encode_player_position(*next_tp_id, *player_pos, 0.0, 0.0),
                    )
                    .await?;
                    state.world.broadcast_others(
                        entity_id,
                        s2c::TELEPORT_ENTITY,
                        encode_teleport_entity(entity_id, *player_pos, 0.0, 0.0, false),
                    );
                    send_chat(conn, &format!("Teleported to ({x:.1}, {y:.1}, {z:.1}).")).await?;
                } else {
                    send_chat(conn, "Invalid coordinates for /tp.").await?;
                }
            } else if parts.len() >= 5 {
                if !is_op && !parts[1].eq_ignore_ascii_case(sender_username) && parts[1] != "@s" {
                    send_chat(conn, "You do not have operator permission.").await?;
                    return Ok(());
                }
                let is_self = parts[1] == "@s" || parts[1].eq_ignore_ascii_case(sender_username);
                let (src_eid, src_name) = if is_self {
                    (entity_id, sender_username.to_owned())
                } else if let Some(found) = state.world.find_player_by_name(parts[1]) {
                    (found.0, found.1)
                } else {
                    send_chat(conn, &format!("Player '{}' is not online.", parts[1])).await?;
                    return Ok(());
                };
                if let (Ok(x), Ok(y), Ok(z)) = (
                    parts[2].parse::<f64>(),
                    parts[3].parse::<f64>(),
                    parts[4].parse::<f64>(),
                ) {
                    let dest_pos = [x, y, z];
                    state
                        .world
                        .update_player_transform(src_eid, dest_pos, 0.0, 0.0);
                    *next_tp_id += 1;
                    let pos_pkt = encode_player_position(*next_tp_id, dest_pos, 0.0, 0.0);
                    if src_eid == entity_id {
                        *player_pos = dest_pos;
                        conn.send_packet(s2c::PLAYER_POSITION, &pos_pkt).await?;
                    } else {
                        state
                            .world
                            .send_to_player(src_eid, s2c::PLAYER_POSITION, pos_pkt);
                    }
                    state.world.broadcast_others(
                        src_eid,
                        s2c::TELEPORT_ENTITY,
                        encode_teleport_entity(src_eid, dest_pos, 0.0, 0.0, false),
                    );
                    let msg = format!("Teleported {src_name} to ({x:.1}, {y:.1}, {z:.1}).");
                    send_chat(conn, &msg).await?;
                } else {
                    send_chat(conn, "Invalid coordinates for /tp.").await?;
                }
            } else {
                send_chat(conn, "Usage: /tp [player] <x y z | target>").await?;
            }
        }
        "setblock" => {
            if parts.len() < 5 {
                send_chat(conn, "Usage: /setblock <x> <y> <z> <block>").await?;
                return Ok(());
            }
            if let (Ok(x), Ok(y), Ok(z)) = (
                parts[1].parse::<i32>(),
                parts[2].parse::<i32>(),
                parts[3].parse::<i32>(),
            ) {
                let raw_name = parts[4];
                if let Some(st) = generated_blocks::parse_block_state_spec(raw_name) {
                    if state.world.set_block(x, y, z, st) {
                        state
                            .world
                            .broadcast_all(s2c::BLOCK_UPDATE, encode_block_update(x, y, z, st));
                        send_chat(conn, &format!("Placed {raw_name} at ({x}, {y}, {z}).")).await?;
                    } else {
                        send_chat(conn, "Y coordinate must be within -64..319.").await?;
                    }
                } else {
                    send_chat(conn, &format!("Unknown block '{raw_name}'.")).await?;
                }
            }
        }
        "save" => match state.world.save_dirty_chunks(true).await {
            Ok(saved) => {
                send_chat(
                    conn,
                    &format!("Saved {saved} chunks to Anvil .mca region files."),
                )
                .await?;
            }
            Err(err) => {
                warn!(error = %err, "Anvil save command failed");
                send_chat(conn, "World save failed — check server logs.").await?;
            }
        },
        other => {
            send_chat(
                conn,
                &format!("Unknown command '/{other}'. Type /help for commands."),
            )
            .await?;
        }
    }
    Ok(())
}

async fn handle_play(
    conn: &mut FramedConnection,
    username: &str,
    uuid: Uuid,
    properties: Vec<ProfileProperty>,
    state: &SharedServerState,
) -> Result<()> {
    use generated_packets::play::{clientbound as s2c, serverbound as c2s};

    let entity_id = state.next_entity_id.fetch_add(1, Ordering::Relaxed);
    let mut game_mode = GameMode::from_name(&state.props.gamemode);
    let spawn_pos = [8.0, -58.0, 8.0];

    let existing_players = state.world.snapshot_players();
    let existing_mobs = state.world.snapshot_mobs();
    let existing_arrows = state.world.snapshot_arrows();
    let existing_drops = state.world.snapshot_item_drops();
    let mut broadcast_rx = state.world.subscribe();

    let starter_inv = PlayerInventory::new_starter_kit();
    let self_player = ConnectedPlayer {
        entity_id,
        username: username.to_owned(),
        uuid,
        properties: properties.clone(),
        position: spawn_pos,
        yaw_deg: 0.0,
        pitch_deg: 0.0,
        on_ground: true,
        sneaking: false,
        sprinting: false,
        active_mining: None,
        container: OpenContainerState::default(),
        next_window_id: 1,
        game_mode,
        vitals: PlayerVitals::new_full(spawn_pos[1]),
        inventory: starter_inv.clone(),
        effects: PlayerEffects::new(),
        bed_spawn: None,
        step_distance: 0.0,
        enchantment_seed: (entity_id.wrapping_mul(1_103_515_245).wrapping_add(12_345))
            ^ (state.world.seed() as i32),
        riding_entity_id: None,
        active_fishing_hook: None,
        mount_screen_eid: None,
    };
    if state.singleplayer_local {
        let mut owner_guard = state
            .singleplayer_owner
            .lock()
            .expect("singleplayer owner lock");
        if owner_guard.is_none() {
            *owner_guard = Some(username.to_owned());
            if !state.acl.is_op(username) {
                let _ = state.acl.grant_op(username, uuid);
                info!(player = %username, "auto-opped singleplayer owner");
            }
        }
    }

    let _online_guard = OnlinePlayerGuard::acquire(state, self_player);

    let overworld_dim_id = generated_registries::SYNCHRONIZED_REGISTRIES
        .iter()
        .find(|&&(reg, _)| reg == "minecraft:dimension_type")
        .and_then(|(_, entries)| entries.iter().position(|&e| e == "minecraft:overworld"))
        .unwrap_or(0) as i32;

    let view_radius = i32::from(state.props.view_distance.clamp(2, 16));
    let sim_radius = i32::from(state.props.simulation_distance.clamp(2, 16));

    let login_pkt = PlayLoginS2c {
        entity_id,
        hardcore: false,
        dimension_names: vec!["minecraft:overworld".into()],
        max_players: state.props.max_players as i32,
        view_distance: view_radius,
        simulation_distance: sim_radius,
        reduced_debug_info: false,
        show_death_screen: true,
        do_limited_crafting: false,
        dimension_type_id: overworld_dim_id,
        dimension_name: "minecraft:overworld".into(),
        hashed_seed: state.world.seed() as i64,
        game_mode,
        is_debug: false,
        is_flat: false,
        portal_cooldown: 0,
        sea_level: -56,
        online_mode: state.props.online_mode,
        enforces_secure_chat: false,
    };
    conn.send_packet(s2c::LOGIN, &login_pkt.encode()).await?;
    conn.send_packet(
        s2c::CHANGE_DIFFICULTY,
        &encode_change_difficulty(state.world.difficulty(), false),
    )
    .await?;

    conn.send_packet(
        s2c::GAME_EVENT,
        &encode_game_event(GAME_EVENT_START_WAITING_CHUNKS, 0.0),
    )
    .await?;

    let mut current_center = ChunkPos { x: 0, z: 0 };
    let mut loaded_chunks = HashSet::new();
    stream_missing_chunks(
        conn,
        current_center,
        view_radius,
        &mut loaded_chunks,
        &state.world,
    )
    .await?;

    // Sync tab-list entries (self + existing players) and spawn existing visible player entities
    let mut tab_entries: Vec<PlayerInfoEntry> = existing_players
        .iter()
        .map(|p| PlayerInfoEntry {
            uuid: p.uuid,
            username: p.username.clone(),
            properties: p.properties.clone(),
            game_mode: p.game_mode,
            latency_ms: 10,
        })
        .collect();
    let self_info = PlayerInfoEntry {
        uuid,
        username: username.to_owned(),
        properties,
        game_mode,
        latency_ms: 5,
    };
    tab_entries.push(self_info.clone());
    conn.send_packet(
        s2c::PLAYER_INFO_UPDATE,
        &encode_player_info_add(&tab_entries),
    )
    .await?;

    for other in &existing_players {
        conn.send_packet(
            s2c::ADD_ENTITY,
            &encode_add_player_entity(
                other.entity_id,
                other.uuid,
                other.position,
                other.yaw_deg,
                other.pitch_deg,
            ),
        )
        .await?;
        if other.sneaking || other.sprinting {
            conn.send_packet(
                s2c::SET_ENTITY_DATA,
                &encode_entity_pose_and_flags(other.entity_id, other.sneaking, other.sprinting),
            )
            .await?;
        }
    }

    for mob in &existing_mobs {
        conn.send_packet(
            s2c::ADD_ENTITY,
            &encode_add_entity(
                mob.entity_id,
                mob.uuid,
                mob.kind.protocol_entity_type(),
                mob.position,
                mob.yaw_deg,
                0.0,
            ),
        )
        .await?;
        if mob.kind.is_equine() {
            conn.send_packet(
                s2c::SET_ENTITY_DATA,
                &encode_horse_metadata(
                    mob.entity_id,
                    mob.is_baby,
                    mob.tamed,
                    (mob.kind == MobKind::Horse).then_some(mob.horse_variant),
                    mob.kind.is_chested_equine().then_some(mob.has_chest),
                ),
            )
            .await?;
            if mob.saddle_equipped || mob.horse_armor_item > 0 {
                let s_item = if mob.saddle_equipped {
                    ItemStack::new(item_id::SADDLE, 1)
                } else {
                    ItemStack::EMPTY
                };
                let a_item = if mob.horse_armor_item > 0 {
                    ItemStack::new(mob.horse_armor_item, 1)
                } else {
                    ItemStack::EMPTY
                };
                conn.send_packet(
                    s2c::SET_EQUIPMENT,
                    &encode_set_equipment(
                        mob.entity_id,
                        &[(7, to_wire_item(&s_item)), (6, to_wire_item(&a_item))],
                    ),
                )
                .await?;
            }
        } else if mob.is_baby || mob.sheared {
            let sheep_opt = (mob.kind == MobKind::Sheep).then_some(mob.sheared);
            conn.send_packet(
                s2c::SET_ENTITY_DATA,
                &encode_entity_metadata_ageable(mob.entity_id, mob.is_baby, sheep_opt),
            )
            .await?;
        }
        if let Some(holder_eid) = mob.leash_holder_eid {
            conn.send_packet(
                s2c::SET_ENTITY_LINK,
                &encode_set_entity_link(mob.entity_id, holder_eid),
            )
            .await?;
        }
    }

    for veh in &state.world.snapshot_vehicles() {
        conn.send_packet(
            s2c::ADD_ENTITY,
            &encode_add_entity(
                veh.entity_id,
                veh.uuid,
                veh.kind.protocol_entity_type(),
                veh.position,
                veh.yaw_deg,
                0.0,
            ),
        )
        .await?;
        if veh.kind.is_boat() && (veh.paddle_left || veh.paddle_right) {
            conn.send_packet(
                s2c::SET_ENTITY_DATA,
                &encode_boat_metadata(veh.entity_id, veh.paddle_left, veh.paddle_right),
            )
            .await?;
        }
        if !veh.passengers.is_empty() {
            conn.send_packet(
                s2c::SET_PASSENGERS,
                &encode_set_passengers(veh.entity_id, &veh.passengers),
            )
            .await?;
        }
    }

    for hook in &state.world.snapshot_fishing_hooks() {
        conn.send_packet(
            s2c::ADD_ENTITY,
            &encode_add_entity(
                hook.entity_id,
                hook.uuid,
                WorldFishingHook::PROTOCOL_ENTITY_TYPE,
                hook.position,
                hook.yaw_deg,
                hook.pitch_deg,
            ),
        )
        .await?;
        conn.send_packet(
            s2c::SET_ENTITY_DATA,
            &encode_fishing_hook_metadata(hook.entity_id, hook.hooked_entity_id, hook.is_biting()),
        )
        .await?;
    }

    for orb in &state.world.snapshot_xp_orbs() {
        conn.send_packet(
            s2c::ADD_ENTITY,
            &encode_add_entity(
                orb.entity_id,
                orb.uuid,
                WorldXpOrb::PROTOCOL_ENTITY_TYPE,
                orb.position,
                0.0,
                0.0,
            ),
        )
        .await?;
        conn.send_packet(
            s2c::SET_ENTITY_DATA,
            &encode_experience_orb_metadata(orb.entity_id, orb.xp_value),
        )
        .await?;
    }

    for drop in &existing_drops {
        conn.send_packet(
            s2c::ADD_ENTITY,
            &encode_add_entity(
                drop.entity_id,
                drop.uuid,
                WorldItemDrop::PROTOCOL_ENTITY_TYPE,
                drop.position,
                0.0,
                0.0,
            ),
        )
        .await?;
    }
    for arrow in &existing_arrows {
        conn.send_packet(
            s2c::ADD_ENTITY,
            &encode_add_entity(
                arrow.entity_id,
                arrow.uuid,
                WorldArrow::PROTOCOL_ENTITY_TYPE,
                arrow.position,
                arrow.yaw_deg,
                arrow.pitch_deg,
            ),
        )
        .await?;
        if let Some(pid) = arrow.potion_id {
            conn.send_packet(
                s2c::SET_ENTITY_DATA,
                &encode_tipped_arrow_metadata(arrow.entity_id, potion_color(pid)),
            )
            .await?;
        }
    }
    for cloud in state.world.snapshot_area_clouds() {
        conn.send_packet(
            s2c::ADD_ENTITY,
            &encode_add_entity(
                cloud.entity_id,
                cloud.uuid,
                WorldAreaEffectCloud::PROTOCOL_ENTITY_TYPE,
                cloud.position,
                0.0,
                0.0,
            ),
        )
        .await?;
        conn.send_packet(
            s2c::SET_ENTITY_DATA,
            &encode_area_effect_cloud_metadata(
                cloud.entity_id,
                cloud.radius,
                cloud.ticks_alive < cloud.wait_ticks,
                cloud.argb_color,
            ),
        )
        .await?;
    }

    let (gt, dt) = state.world.clock_snapshot();
    conn.send_packet(s2c::SET_TIME, &encode_set_time_26_3(gt, dt, 1.0))
        .await?;
    if state.world.is_raining() {
        conn.send_packet(s2c::GAME_EVENT, &encode_game_event(1, 0.0))
            .await?;
        conn.send_packet(s2c::GAME_EVENT, &encode_game_event(7, 1.0))
            .await?;
    }
    sync_player_inventory(conn, &starter_inv).await?;
    conn.send_packet(
        s2c::RECIPE_BOOK_SETTINGS,
        &encode_recipe_book_settings(&RecipeBookSettings::default()),
    )
    .await?;
    let rb_entries = build_recipe_book_add_entries();
    if !rb_entries.is_empty() {
        conn.send_packet(
            s2c::RECIPE_BOOK_ADD,
            &encode_recipe_book_add(&rb_entries, true),
        )
        .await?;
    }

    conn.send_packet(s2c::SET_HEALTH, &encode_set_health(20.0, 20, 5.0))
        .await?;
    conn.send_packet(s2c::SET_EXPERIENCE, &encode_set_experience(0.0, 0, 0))
        .await?;

    // Broadcast this new player's tab entry + visible 3D entity to all other online players!
    state.world.broadcast_others(
        entity_id,
        s2c::PLAYER_INFO_UPDATE,
        encode_player_info_add(&[self_info]),
    );
    state.world.broadcast_others(
        entity_id,
        s2c::ADD_ENTITY,
        encode_add_player_entity(entity_id, uuid, spawn_pos, 0.0, 0.0),
    );

    let mut next_tp_id = 1i32;
    conn.send_packet(
        s2c::PLAYER_POSITION,
        &encode_player_position(next_tp_id, spawn_pos, 0.0, 0.0),
    )
    .await?;

    state.world.broadcast_all(
        s2c::SYSTEM_CHAT,
        encode_system_chat(&format!("{username} joined the game"), false),
    );
    send_chat(
        conn,
        "Welcome to Solara-Sky (MC 26.3)! Procedural terrain, lighting & multiplayer entities active.",
    )
    .await?;

    info!(
        %username,
        %uuid,
        entity_id,
        chunks = loaded_chunks.len(),
        "player spawned in Solara-Sky procedural world"
    );

    let mut keep_alive_tick = tokio::time::interval(Duration::from_secs(10));
    keep_alive_tick.tick().await;
    let mut player_pos = spawn_pos;
    let mut player_yaw = 0.0f32;
    let mut player_pitch = 0.0f32;
    let mut held_slot: usize = 0;

    loop {
        tokio::select! {
            _ = keep_alive_tick.tick() => {
                let id = SystemTime::now()
                    .duration_since(UNIX_EPOCH)
                    .unwrap_or_default()
                    .as_millis() as i64;
                let mut w = PacketWriter::with_capacity(8);
                w.write_i64(id);
                conn.send_packet(s2c::KEEP_ALIVE, w.as_slice()).await?;
            }
            bcast = broadcast_rx.recv() => {
                match bcast {
                    Ok(BroadcastEvent::Packet { exclude_entity_id, packet_id, payload })
                        if exclude_entity_id != Some(entity_id) =>
                    {
                        conn.send_packet(packet_id, &payload).await?;
                    }
                    Ok(BroadcastEvent::DirectPlayer { target_entity_id, packet_id, payload })
                        if target_entity_id == entity_id =>
                    {
                        conn.send_packet(packet_id, &payload).await?;
                    }
                    Ok(BroadcastEvent::Kick { target_username_lower, reason })
                        if target_username_lower == username.to_ascii_lowercase() =>
                    {
                        conn.send_packet(s2c::DISCONNECT, &encode_nbt_disconnect(&reason)).await?;
                        return Ok(());
                    }
                    _ => {}
                }
            }
            pkt_res = conn.read_packet() => {
                let Some((pkt_id, payload)) = pkt_res? else {
                    info!(%username, "player disconnected cleanly");
                    state.world.broadcast_all(
                        s2c::SYSTEM_CHAT,
                        encode_system_chat(&format!("{username} left the game"), false),
                    );
                    return Ok(());
                };
                match pkt_id {
                    c2s::ACCEPT_TELEPORTATION => {
                        let mut r = PacketReader::new(&payload);
                        let ack = AcceptTeleportC2s::decode(&mut r)?;
                        player_pos = [ack.x, ack.y, ack.z];
                        player_yaw = ack.yaw;
                        player_pitch = ack.pitch;
                        state.world.update_player_transform(entity_id, player_pos, player_yaw, player_pitch);
                    }
                    c2s::MOVE_PLAYER_POS => {
                        let mut r = PacketReader::new(&payload);
                        player_pos = [r.read_f64()?, r.read_f64()?, r.read_f64()?];
                        let flags = r.read_u8()?;
                        let on_ground = (flags & 1) != 0;
                        apply_player_move_updates(
                            conn,
                            state,
                            entity_id,
                            username,
                            player_pos,
                            player_yaw,
                            player_pitch,
                            on_ground,
                            view_radius,
                            &mut current_center,
                            &mut loaded_chunks,
                        )
                        .await?;
                    }
                    c2s::MOVE_PLAYER_POS_ROT => {
                        let mut r = PacketReader::new(&payload);
                        player_pos = [r.read_f64()?, r.read_f64()?, r.read_f64()?];
                        player_yaw = r.read_f32()?;
                        player_pitch = r.read_f32()?;
                        let flags = r.read_u8()?;
                        let on_ground = (flags & 1) != 0;
                        apply_player_move_updates(
                            conn,
                            state,
                            entity_id,
                            username,
                            player_pos,
                            player_yaw,
                            player_pitch,
                            on_ground,
                            view_radius,
                            &mut current_center,
                            &mut loaded_chunks,
                        )
                        .await?;
                    }
                    c2s::PLAYER_INPUT => {
                        let mut r = PacketReader::new(&payload);
                        let inp = PlayerInputFlags::decode(&mut r)?;
                        let sneak = inp.sneaking();
                        let sprint = inp.sprinting() && !sneak;
                        if sneak
                            && let Some((vid, remaining, dismount_pos)) =
                                state.world.dismount_player(entity_id)
                        {
                            player_pos = dismount_pos;
                            state.world.broadcast_all(
                                s2c::SET_PASSENGERS,
                                encode_set_passengers(vid, &remaining),
                            );
                        }
                        let (changed, meta_args) = state
                            .world
                            .mutate_player(entity_id, |p| {
                                let diff = p.sneaking != sneak || p.sprinting != sprint;
                                p.sneaking = sneak;
                                p.sprinting = sprint;
                                (
                                    diff,
                                    (
                                        p.vitals.fire_ticks > 0,
                                        sneak,
                                        sprint,
                                        p.vitals.air_supply,
                                    ),
                                )
                            })
                            .unwrap_or((false, (false, sneak, sprint, 300)));
                        if changed {
                            state.world.broadcast_others(
                                entity_id,
                                s2c::SET_ENTITY_DATA,
                                encode_entity_metadata_full(
                                    entity_id,
                                    meta_args.0,
                                    meta_args.1,
                                    meta_args.2,
                                    meta_args.3,
                                ),
                            );
                        }
                    }
                    c2s::ATTACK => {
                        let mut r = PacketReader::new(&payload);
                        let target_id = decode_attack_entity(&mut r)?;
                        if target_id != entity_id {
                            let (weapon_dmg, melee_wear) = state
                                .world
                                .mutate_player(entity_id, |p| {
                                    let held = p.inventory.held_stack();
                                    let dmg =
                                        held.melee_attack_damage() + p.effects.melee_damage_bonus();
                                    let wear = if held.tool_category_and_tier().0
                                        == ToolCategory::Sword
                                    {
                                        1u16
                                    } else {
                                        2u16
                                    };
                                    (dmg, wear)
                                })
                                .unwrap_or((4.0, 1));
                            let mut hit_landed = false;
                            if let Some((mob, hurt_yaw, died)) =
                                state.world.attack_mob(target_id, player_pos, weapon_dmg.max(5.0))
                            {
                                hit_landed = true;
                                crate::sounds::broadcast_mob_hurt_sound(&state.world, mob.entity_id);
                                state.world.broadcast_all(
                                    s2c::HURT_ANIMATION,
                                    encode_hurt_animation(mob.entity_id, hurt_yaw),
                                );
                                if died {
                                    state.world.broadcast_all(
                                        s2c::REMOVE_ENTITIES,
                                        encode_remove_entities(&[mob.entity_id]),
                                    );
                                    let (loot_item, loot_cnt) = mob.kind.death_loot();
                                    let drop_eid =
                                        state.next_entity_id.fetch_add(1, Ordering::Relaxed);
                                    let drop = state.world.spawn_item_drop(
                                        drop_eid,
                                        loot_item,
                                        loot_cnt,
                                        mob.position,
                                    );
                                    state.world.broadcast_all(
                                        s2c::ADD_ENTITY,
                                        encode_add_entity(
                                            drop.entity_id,
                                            drop.uuid,
                                            WorldItemDrop::PROTOCOL_ENTITY_TYPE,
                                            drop.position,
                                            0.0,
                                            0.0,
                                        ),
                                    );
                                    if !mob.is_baby {
                                        spawn_and_broadcast_xp_orb(
                                            state,
                                            mob.position,
                                            mob.kind.death_xp(),
                                        );
                                    }
                                } else {
                                    state.world.broadcast_all(
                                        s2c::TELEPORT_ENTITY,
                                        encode_teleport_entity(
                                            mob.entity_id,
                                            mob.position,
                                            mob.yaw_deg,
                                            0.0,
                                            true,
                                        ),
                                    );
                                }
                            } else if let Some((victim, _dealt, hurt_yaw)) =
                                state.world.attack_player(target_id, player_pos, weapon_dmg)
                            {
                                hit_landed = true;
                                for (armor_idx, ast) in victim.inventory.armor.iter().enumerate() {
                                    state.world.send_direct(
                                        victim.entity_id,
                                        s2c::SET_PLAYER_INVENTORY,
                                        encode_set_player_inventory_slot_full(
                                            36 + armor_idx,
                                            to_wire_item(ast),
                                        ),
                                    );
                                }
                                let v_slot = victim.inventory.selected_hotbar.min(8);
                                let v_held = victim.inventory.main[v_slot];
                                state.world.send_direct(
                                    victim.entity_id,
                                    s2c::SET_PLAYER_INVENTORY,
                                    encode_set_player_inventory_slot_full(
                                        v_slot,
                                        to_wire_item(&v_held),
                                    ),
                                );
                                state.world.broadcast_all(
                                    s2c::HURT_ANIMATION,
                                    encode_hurt_animation(victim.entity_id, hurt_yaw),
                                );
                                crate::sounds::broadcast_player_hurt_sound(
                                    &state.world,
                                    victim.entity_id,
                                );
                                state.world.send_direct(
                                    victim.entity_id,
                                    s2c::SET_HEALTH,
                                    encode_set_health(
                                        victim.vitals.health,
                                        victim.vitals.food,
                                        victim.vitals.saturation,
                                    ),
                                );
                                state.world.send_direct(
                                    victim.entity_id,
                                    s2c::PLAYER_POSITION,
                                    encode_player_position(
                                        9000 + victim.entity_id,
                                        victim.position,
                                        victim.yaw_deg,
                                        victim.pitch_deg,
                                    ),
                                );
                                state.world.broadcast_others(
                                    victim.entity_id,
                                    s2c::TELEPORT_ENTITY,
                                    encode_teleport_entity(
                                        victim.entity_id,
                                        victim.position,
                                        victim.yaw_deg,
                                        victim.pitch_deg,
                                        false,
                                    ),
                                );
                                if victim.vitals.is_dead() {
                                    state.world.broadcast_all(
                                        s2c::SYSTEM_CHAT,
                                        encode_system_chat(
                                            &format!("{} was slain by {username}", victim.username),
                                            false,
                                        ),
                                    );
                                    if let Some((v, _)) = state.world.grant_player_xp(entity_id, 15)
                                    {
                                        conn.send_packet(
                                            s2c::SET_EXPERIENCE,
                                            &encode_set_experience(
                                                v.xp_progress,
                                                v.xp_level,
                                                v.total_xp,
                                            ),
                                        )
                                        .await?;
                                    }
                                }
                            }
                            if hit_landed
                                && game_mode == GameMode::Survival
                                && let Some(Some((w_slot, w_st, _))) =
                                    state.world.mutate_player(entity_id, |p| {
                                        let roll = (state.world.clock_snapshot().0 as u8)
                                            .wrapping_add(entity_id as u8);
                                        p.inventory.damage_held_item_with_roll(melee_wear, roll)
                                    })
                            {
                                conn.send_packet(
                                    s2c::SET_PLAYER_INVENTORY,
                                    &encode_set_player_inventory_slot_full(
                                        w_slot,
                                        to_wire_item(&w_st),
                                    ),
                                )
                                .await?;
                            }
                        }
                    }
                    c2s::CLIENT_COMMAND => {
                        let mut r = PacketReader::new(&payload);
                        if decode_client_command(&mut r)? == CLIENT_CMD_PERFORM_RESPAWN {
                            let (target_spawn, vitals, cleared_fx) = state
                                .world
                                .mutate_player(entity_id, |p| {
                                    let dest = p.bed_spawn.unwrap_or(spawn_pos);
                                    p.position = dest;
                                    p.vitals.respawn_reset(dest[1]);
                                    let cleared = p.effects.clear();
                                    (dest, p.vitals, cleared)
                                })
                                .unwrap_or_else(|| {
                                    (spawn_pos, PlayerVitals::new_full(spawn_pos[1]), Vec::new())
                                });
                            player_pos = target_spawn;
                            player_yaw = 0.0;
                            player_pitch = 0.0;
                            for eid in cleared_fx {
                                conn.send_packet(
                                    s2c::REMOVE_MOB_EFFECT,
                                    &encode_remove_mob_effect(entity_id, eid),
                                )
                                .await?;
                            }
                            conn.send_packet(
                                s2c::RESPAWN,
                                &encode_respawn(
                                    overworld_dim_id,
                                    "minecraft:overworld",
                                    state.world.seed() as i64,
                                    game_mode,
                                    -56,
                                    0,
                                ),
                            )
                            .await?;
                            conn.send_packet(
                                s2c::SET_HEALTH,
                                &encode_set_health(vitals.health, vitals.food, vitals.saturation),
                            )
                            .await?;
                            next_tp_id += 1;
                            conn.send_packet(
                                s2c::PLAYER_POSITION,
                                &encode_player_position(next_tp_id, target_spawn, 0.0, 0.0),
                            )
                            .await?;
                            state.world.broadcast_others(
                                entity_id,
                                s2c::TELEPORT_ENTITY,
                                encode_teleport_entity(entity_id, target_spawn, 0.0, 0.0, true),
                            );
                        }
                    }
                    c2s::COMMAND_SUGGESTION => {
                        let mut r = PacketReader::new(&payload);
                        let (tx_id, input) = decode_command_suggestion(&mut r)?;
                        let is_op = state.acl.is_op(username)
                            || (!state.props.online_mode && !state.acl.has_any_ops());
                        let online = state.world.online_usernames();
                        let (start, length, matches) =
                            complete_command_input(&input, is_op, &online);
                        conn.send_packet(
                            s2c::COMMAND_SUGGESTIONS,
                            &encode_command_suggestions(tx_id, start, length, &matches),
                        )
                        .await?;
                    }
                    c2s::MOVE_PLAYER_ROT => {
                        let mut r = PacketReader::new(&payload);
                        player_yaw = r.read_f32()?;
                        player_pitch = r.read_f32()?;
                        let flags = r.read_u8()?;
                        state.world.update_player_transform(entity_id, player_pos, player_yaw, player_pitch);
                        state.world.broadcast_others(
                            entity_id,
                            s2c::TELEPORT_ENTITY,
                            encode_teleport_entity(entity_id, player_pos, player_yaw, player_pitch, (flags & 1) != 0),
                        );
                    }
                    c2s::SET_CARRIED_ITEM => {
                        let mut r = PacketReader::new(&payload);
                        let slot = usize::from(r.read_u16()?);
                        if slot < HOTBAR_BLOCKS.len() {
                            held_slot = slot;
                            state.world.mutate_player(entity_id, |p| {
                                p.inventory.selected_hotbar = slot;
                            });
                        }
                    }
                    c2s::PUNCH => {
                        let mut r = PacketReader::new(&payload);
                        let hand = r.read_varint().unwrap_or(0);
                        let anim = if hand == 0 { 0u8 } else { 3u8 };
                        state
                            .world
                            .broadcast_others(entity_id, s2c::ANIMATE, encode_animate(entity_id, anim));
                    }
                    c2s::USE_ITEM => {
                        let mut r = PacketReader::new(&payload);
                        let (hand, seq, y_rot, x_rot) = decode_use_item_rot(&mut r)?;
                        if hand == 0 {
                            let held_now = state
                                .world
                                .mutate_player(entity_id, |p| p.inventory.main[held_slot])
                                .unwrap_or(ItemStack::EMPTY);

                            if held_now.item_id == item_id::BUCKET
                                || held_now.item_id == item_id::WATER_BUCKET
                                || held_now.item_id == item_id::LAVA_BUCKET
                            {
                                let yaw_r = f64::from(y_rot).to_radians();
                                let pitch_r = f64::from(x_rot).to_radians();
                                let look_dir = [
                                    -yaw_r.sin() * pitch_r.cos(),
                                    -pitch_r.sin(),
                                    yaw_r.cos() * pitch_r.cos(),
                                ];
                                let is_sneaking = state
                                    .world
                                    .mutate_player(entity_id, |p| p.sneaking)
                                    .unwrap_or(false);
                                let eye_h = if is_sneaking { 1.27 } else { 1.62 };
                                let eye = [player_pos[0], player_pos[1] + eye_h, player_pos[2]];
                                if let Some((hit_pos, adj_pos)) =
                                    sky_world::fluids::raycast_fluid_or_block(
                                        eye,
                                        look_dir,
                                        5.0,
                                        &|qx, qy, qz| state.world.get_block(qx, qy, qz),
                                    )
                                {
                                    apply_bucket_interaction(
                                        conn,
                                        state,
                                        entity_id,
                                        username,
                                        uuid,
                                        game_mode,
                                        held_slot,
                                        held_now,
                                        hit_pos,
                                        adj_pos,
                                        is_sneaking,
                                    )
                                    .await?;
                                }
                            } else if held_now.item_id == item_id::POTION {
                                let pid = held_now.potion_id_opt().unwrap_or(0);
                                let applied = state.world.apply_potion_to_player(entity_id, pid, 1.0);
                                for (eff_id, amp, dur) in applied.effects {
                                    conn.send_packet(
                                        s2c::UPDATE_MOB_EFFECT,
                                        &encode_update_mob_effect(entity_id, eff_id, amp, dur),
                                    )
                                    .await?;
                                }
                                if let Some(vitals) = applied.vitals_changed {
                                    conn.send_packet(
                                        s2c::SET_HEALTH,
                                        &encode_set_health(
                                            vitals.health,
                                            vitals.food,
                                            vitals.saturation,
                                        ),
                                    )
                                    .await?;
                                }
                                if game_mode != GameMode::Creative
                                    && let Some(slot_after) = state.world.mutate_player(entity_id, |p| {
                                        p.inventory.main[held_slot] =
                                            ItemStack::new(item_id::GLASS_BOTTLE, 1);
                                        p.inventory.main[held_slot]
                                    })
                                {
                                    conn.send_packet(
                                        s2c::SET_PLAYER_INVENTORY,
                                        &encode_set_player_inventory_slot_full(
                                            held_slot,
                                            to_wire_item(&slot_after),
                                        ),
                                    )
                                    .await?;
                                }
                                crate::sounds::broadcast_drink_sound(&state.world, entity_id);
                            } else if held_now.item_id == item_id::SPLASH_POTION
                                || held_now.item_id == item_id::LINGERING_POTION
                            {
                                let is_lingering = held_now.item_id == item_id::LINGERING_POTION;
                                let pid = held_now.potion_id_opt().unwrap_or(0);
                                let proj_id = state.next_entity_id.fetch_add(1, Ordering::Relaxed);
                                let eye = [player_pos[0], player_pos[1] + 1.62, player_pos[2]];
                                let proj = state.world.spawn_thrown_potion(
                                    proj_id,
                                    entity_id,
                                    eye,
                                    y_rot,
                                    x_rot,
                                    is_lingering,
                                    pid,
                                );
                                state.world.broadcast_all(
                                    s2c::ADD_ENTITY,
                                    encode_add_entity(
                                        proj.entity_id,
                                        proj.uuid,
                                        proj.protocol_entity_type(),
                                        proj.position,
                                        y_rot,
                                        x_rot,
                                    ),
                                );
                                state.world.broadcast_all(
                                    s2c::SET_ENTITY_DATA,
                                    encode_thrown_potion_metadata(
                                        proj.entity_id,
                                        held_now.item_id,
                                        pid,
                                    ),
                                );
                                crate::sounds::broadcast_potion_throw_sound(
                                    &state.world,
                                    player_pos,
                                    is_lingering,
                                );
                                if game_mode != GameMode::Creative
                                    && let Some(slot_after) = state.world.mutate_player(entity_id, |p| {
                                        p.inventory.consume_slot(held_slot, 1)
                                            .unwrap_or(ItemStack::EMPTY)
                                    })
                                {
                                    conn.send_packet(
                                        s2c::SET_PLAYER_INVENTORY,
                                        &encode_set_player_inventory_slot_full(
                                            held_slot,
                                            to_wire_item(&slot_after),
                                        ),
                                    )
                                    .await?;
                                }
                            } else if held_now.item_id == item_id::BOW {
                                let power_lvl = held_now.enchantment_level(ench_id::POWER);
                                let roll = (state.world.clock_snapshot().0 as u8)
                                    .wrapping_add(entity_id as u8);
                                let shot = if game_mode == GameMode::Creative {
                                    let tipped = state
                                        .world
                                        .mutate_player(entity_id, |p| {
                                            p.inventory
                                                .main
                                                .iter()
                                                .find(|s| s.item_id == item_id::TIPPED_ARROW)
                                                .and_then(|s| s.potion_id_opt())
                                        })
                                        .flatten();
                                    Some((None, tipped))
                                } else {
                                    state
                                        .world
                                        .mutate_player(entity_id, |p| {
                                            let ammo_slot = p
                                                .inventory
                                                .main
                                                .iter()
                                                .position(|s| {
                                                    !s.is_empty()
                                                        && (s.item_id == item_id::ARROW
                                                            || s.item_id == item_id::TIPPED_ARROW)
                                                });
                                            if let Some(a_idx) = ammo_slot {
                                                let tipped_pid = if p.inventory.main[a_idx].item_id
                                                    == item_id::TIPPED_ARROW
                                                {
                                                    p.inventory.main[a_idx].potion_id_opt()
                                                } else {
                                                    None
                                                };
                                                p.inventory.consume_slot(a_idx, 1);
                                                let _ = p
                                                    .inventory
                                                    .damage_held_item_with_roll(1, roll);
                                                Some((Some(p.inventory.clone()), tipped_pid))
                                            } else {
                                                None
                                            }
                                        })
                                        .flatten()
                                };
                                if let Some((maybe_inv, tipped_pid)) = shot {
                                    crate::sounds::broadcast_bow_shoot_sound(&state.world, entity_id);
                                    let arrow_id =
                                        state.next_entity_id.fetch_add(1, Ordering::Relaxed);
                                    let eye = [player_pos[0], player_pos[1] + 1.62, player_pos[2]];
                                    let arrow = state.world.spawn_arrow_with_potion(
                                        arrow_id,
                                        entity_id,
                                        eye,
                                        y_rot,
                                        x_rot,
                                        power_lvl,
                                        tipped_pid,
                                    );
                                    state.world.broadcast_all(
                                        s2c::ADD_ENTITY,
                                        encode_add_entity(
                                            arrow.entity_id,
                                            arrow.uuid,
                                            WorldArrow::PROTOCOL_ENTITY_TYPE,
                                            arrow.position,
                                            arrow.yaw_deg,
                                            arrow.pitch_deg,
                                        ),
                                    );
                                    if let Some(pid) = tipped_pid {
                                        state.world.broadcast_all(
                                            s2c::SET_ENTITY_DATA,
                                            encode_tipped_arrow_metadata(
                                                arrow.entity_id,
                                                potion_color(pid),
                                            ),
                                        );
                                    }
                                    if let Some(inv_after) = maybe_inv {
                                        sync_player_inventory(conn, &inv_after).await?;
                                    }
                                }
                            } else if held_now.armor_slot_and_defense().is_some() {
                                if let Some(Some((armor_idx, inv_after, total_def))) =
                                    state.world.mutate_player(entity_id, |p| {
                                        let piece = p.inventory.main[held_slot];
                                        let (a_idx, displaced) = p.inventory.equip_armor(piece)?;
                                        p.inventory.main[held_slot] = displaced;
                                        let def = p.inventory.total_armor_points();
                                        Some((a_idx, p.inventory.clone(), def))
                                    })
                                {
                                    sync_player_inventory(conn, &inv_after).await?;
                                    send_chat(
                                        conn,
                                        &format!(
                                            "[Armor] Equipped {} (slot #{armor_idx}, Defense: {total_def}/20).",
                                            held_now
                                                .key()
                                                .unwrap_or("armor")
                                                .trim_start_matches("minecraft:")
                                        ),
                                    )
                                    .await?;
                                }
                            } else if held_now.item_id == item_id::FISHING_ROD {
                                handle_fishing_rod_use(
                                    conn,
                                    state,
                                    entity_id,
                                    player_pos,
                                    y_rot,
                                    x_rot,
                                    game_mode,
                                    held_slot,
                                )
                                .await?;
                            } else if let Some(Some((vitals, updated_slot, gapple))) =
                                state.world.mutate_player(entity_id, |p| {
                                    let held = p.inventory.main[held_slot];
                                    let (pts, sat) = held.food_nutrition()?;
                                    let is_gapple = held.item_id == item_id::GOLDEN_APPLE;
                                    if is_gapple || p.vitals.eat_food(pts, sat) {
                                        if is_gapple {
                                            p.vitals.food = (p.vitals.food + pts).clamp(0, 20);
                                            p.vitals.saturation =
                                                (p.vitals.saturation + sat).min(20.0);
                                            p.effects.apply(effect_id::REGENERATION, 1, 100);
                                            p.effects.apply(effect_id::RESISTANCE, 0, 1200);
                                        }
                                        let slot_after = p.inventory.consume_slot(held_slot, 1)?;
                                        Some((p.vitals, slot_after, is_gapple))
                                    } else {
                                        None
                                    }
                                })
                            {
                                crate::sounds::broadcast_eat_sound(&state.world, entity_id);
                                conn.send_packet(
                                    s2c::SET_HEALTH,
                                    &encode_set_health(vitals.health, vitals.food, vitals.saturation),
                                )
                                .await?;
                                conn.send_packet(
                                    s2c::SET_PLAYER_INVENTORY,
                                    &encode_set_player_inventory_slot_full(
                                        held_slot,
                                        to_wire_item(&updated_slot),
                                    ),
                                )
                                .await?;
                                if gapple {
                                    conn.send_packet(
                                        s2c::UPDATE_MOB_EFFECT,
                                        &encode_update_mob_effect(
                                            entity_id,
                                            effect_id::REGENERATION,
                                            1,
                                            100,
                                        ),
                                    )
                                    .await?;
                                    conn.send_packet(
                                        s2c::UPDATE_MOB_EFFECT,
                                        &encode_update_mob_effect(
                                            entity_id,
                                            effect_id::RESISTANCE,
                                            0,
                                            1200,
                                        ),
                                    )
                                    .await?;
                                }
                            }
                        }
                        conn.send_packet(s2c::BLOCK_CHANGED_ACK, &encode_block_changed_ack(seq))
                            .await?;
                    }
                    c2s::PLAYER_ACTION => {
                        let mut r = PacketReader::new(&payload);
                        let act = PlayerActionC2s::decode(&mut r)?;
                        let (bx, by, bz) = act.pos;
                        let air = generated_blocks::default_state::AIR;
                        let old_state = state.world.get_block(bx, by, bz);

                        let (
                            held_tool,
                            held_tier,
                            tool_speed,
                            player_on_ground,
                            held_is_sword,
                            efficiency_lvl,
                            fortune_lvl,
                            silk_touch,
                        ) = state
                            .world
                            .mutate_player(entity_id, |p| {
                                let held = p.inventory.main[held_slot];
                                let (cat, tier) = held.tool_category_and_tier();
                                (
                                    to_harvest_tool(cat),
                                    to_harvest_tier(tier),
                                    held.tool_mining_speed(),
                                    p.on_ground,
                                    cat == ToolCategory::Sword,
                                    held.enchantment_level(ench_id::EFFICIENCY),
                                    held.enchantment_level(ench_id::FORTUNE),
                                    held.enchantment_level(ench_id::SILK_TOUCH) > 0,
                                )
                            })
                            .unwrap_or((
                                HarvestTool::None,
                                HarvestTier::None,
                                1.0,
                                true,
                                false,
                                0,
                                0,
                                false,
                            ));

                        let in_water = state.world.get_block(
                            player_pos[0].floor() as i32,
                            (player_pos[1] + 1.2).floor() as i32,
                            player_pos[2].floor() as i32,
                        ) == generated_blocks::default_state::WATER;
                        let effect_mining_mul = state
                            .world
                            .mutate_player(entity_id, |p| p.effects.mining_speed_multiplier(in_water))
                            .unwrap_or(1.0);
                        let effective_tool_speed = tool_speed * effect_mining_mul;

                        if act.action == PlayerActionC2s::ABORT_DESTROY_BLOCK {
                            state.world.mutate_player(entity_id, |p| {
                                p.active_mining = None;
                            });
                            state.world.broadcast_others(
                                entity_id,
                                s2c::BLOCK_DESTRUCTION,
                                encode_block_destruction(entity_id, (bx, by, bz), 255),
                            );
                        } else {
                            let hardness = block_hardness(old_state);
                            let expected_ticks = expected_break_ticks_enchanted(
                                old_state,
                                held_tool,
                                held_tier,
                                effective_tool_speed,
                                efficiency_lvl,
                                player_on_ground,
                                in_water,
                            );

                            let mut execute_break = false;
                            if act.action == PlayerActionC2s::START_DESTROY_BLOCK {
                                if game_mode == GameMode::Creative || hardness == Some(0.0) {
                                    execute_break = true;
                                } else if let Some(exp) = expected_ticks {
                                    state.world.mutate_player(entity_id, |p| {
                                        p.active_mining = Some(ActiveMining {
                                            pos: (bx, by, bz),
                                            started_at: Instant::now(),
                                            elapsed_ticks: 0,
                                            expected_ticks: exp,
                                            last_stage: Some(0),
                                        });
                                    });
                                    state.world.broadcast_others(
                                        entity_id,
                                        s2c::BLOCK_DESTRUCTION,
                                        encode_block_destruction(entity_id, (bx, by, bz), 0),
                                    );
                                } else {
                                    // Unbreakable block in Survival (e.g. bedrock): resync client
                                    conn.send_packet(
                                        s2c::BLOCK_UPDATE,
                                        &encode_block_update(bx, by, bz, old_state),
                                    )
                                    .await?;
                                }
                            } else if act.action == PlayerActionC2s::STOP_DESTROY_BLOCK {
                                state.world.broadcast_others(
                                    entity_id,
                                    s2c::BLOCK_DESTRUCTION,
                                    encode_block_destruction(entity_id, (bx, by, bz), 255),
                                );
                                let prev_mining = state
                                    .world
                                    .mutate_player(entity_id, |p| p.active_mining.take())
                                    .flatten();

                                if game_mode == GameMode::Creative {
                                    execute_break = true;
                                } else if hardness.is_none() {
                                    conn.send_packet(
                                        s2c::BLOCK_UPDATE,
                                        &encode_block_update(bx, by, bz, old_state),
                                    )
                                    .await?;
                                } else {
                                    let req_ticks = prev_mining
                                        .filter(|m| m.pos == (bx, by, bz))
                                        .map(|m| m.expected_ticks)
                                        .or(expected_ticks)
                                        .unwrap_or(0);
                                    let min_ms = (u128::from(req_ticks) * 50 * 60) / 100;
                                    let elapsed_ms = prev_mining
                                        .filter(|m| m.pos == (bx, by, bz))
                                        .map(|m| m.started_at.elapsed().as_millis())
                                        .unwrap_or(0);
                                    if req_ticks >= 6 && elapsed_ms < min_ms {
                                        // Reject impossibly fast break & restore original block on client!
                                        conn.send_packet(
                                            s2c::BLOCK_UPDATE,
                                            &encode_block_update(bx, by, bz, old_state),
                                        )
                                        .await?;
                                    } else {
                                        execute_break = true;
                                    }
                                }
                            }

                            if execute_break {
                                let post_break_state = if sky_world::fluids::is_waterlogged(old_state) {
                                    sky_world::fluids::fluid_state_id(
                                        sky_world::fluids::FluidKind::Water,
                                        0,
                                    )
                                } else {
                                    air
                                };
                                let mut bev = BlockChangeEvent {
                                    player_username: username.to_owned(),
                                    player_uuid: uuid,
                                    pos: (bx, by, bz),
                                    kind: BlockChangeKind::Break,
                                    new_state_id: post_break_state,
                                    cancelled: false,
                                };
                                state.plugins.fire_block_change(&mut bev);
                                if !bev.cancelled
                                    && old_state != air
                                    && state.world.set_block(bx, by, bz, post_break_state)
                                {
                                    crate::sounds::broadcast_block_break_sound(
                                        &state.world,
                                        old_state,
                                        (bx, by, bz),
                                    );
                                    state.world.broadcast_all(
                                        s2c::BLOCK_UPDATE,
                                        encode_block_update(bx, by, bz, post_break_state),
                                    );
                                    state.world.schedule_fluid_and_neighbors((bx, by, bz));
                                    let mut changed_break = vec![(bx, by, bz)];
                                    if let Some((partner_pos, partner_next)) =
                                        sky_world::placement::structural_break_followup(
                                            (bx, by, bz),
                                            old_state,
                                            &|qx, qy, qz| state.world.get_block(qx, qy, qz),
                                        )
                                        && state.world.set_block(
                                            partner_pos.0,
                                            partner_pos.1,
                                            partner_pos.2,
                                            partner_next,
                                        )
                                    {
                                        state.world.broadcast_all(
                                            s2c::BLOCK_UPDATE,
                                            encode_block_update(
                                                partner_pos.0,
                                                partner_pos.1,
                                                partner_pos.2,
                                                partner_next,
                                            ),
                                        );
                                        changed_break.push(partner_pos);
                                    }
                                    for (np, nst) in sky_world::placement::compute_neighbor_updates(
                                        &changed_break,
                                        &|qx, qy, qz| state.world.get_block(qx, qy, qz),
                                    ) {
                                        if state.world.set_block(np.0, np.1, np.2, nst) {
                                            state.world.broadcast_all(
                                                s2c::BLOCK_UPDATE,
                                                encode_block_update(np.0, np.1, np.2, nst),
                                            );
                                        }
                                    }
                                    state.world.broadcast_all(
                                        s2c::LEVEL_EVENT,
                                        encode_level_event(
                                            2001,
                                            (bx, by, bz),
                                            old_state as i32,
                                            false,
                                        ),
                                    );
                                    if sky_world::lighting::block_emission(old_state) > 0
                                        && let Some(cpkt) =
                                            state.world.reencode_chunk_packet(ChunkPos {
                                                x: bx.div_euclid(16),
                                                z: bz.div_euclid(16),
                                            })
                                    {
                                        state
                                            .world
                                            .broadcast_all(s2c::LEVEL_CHUNK_WITH_LIGHT, cpkt);
                                    }
                                    // Drop any items stored inside broken Chest or Furnace block entities!
                                    for stored in
                                        state.world.drain_broken_block_entity((bx, by, bz))
                                    {
                                        let drop_eid =
                                            state.next_entity_id.fetch_add(1, Ordering::Relaxed);
                                        let drop = state.world.spawn_item_drop(
                                            drop_eid,
                                            stored.item_id,
                                            stored.count,
                                            [bx as f64 + 0.5, by as f64 + 0.35, bz as f64 + 0.5],
                                        );
                                        state.world.broadcast_all(
                                            s2c::ADD_ENTITY,
                                            encode_add_entity(
                                                drop.entity_id,
                                                drop.uuid,
                                                WorldItemDrop::PROTOCOL_ENTITY_TYPE,
                                                drop.position,
                                                0.0,
                                                0.0,
                                            ),
                                        );
                                    }
                                    if game_mode == GameMode::Survival {
                                        // Harvest tier gating: diamond_ore without Iron+ pickaxe drops nothing!
                                        if can_harvest_block(old_state, held_tool, held_tier)
                                            && let Some(br) =
                                                generated_blocks::block_by_state_id(old_state)
                                        {
                                            let loot_block_name = match br.name {
                                                "minecraft:wall_torch" => "minecraft:torch",
                                                "minecraft:soul_wall_torch" => {
                                                    "minecraft:soul_torch"
                                                }
                                                "minecraft:redstone_wall_torch" => {
                                                    "minecraft:redstone_torch"
                                                }
                                                other => other,
                                            };
                                            let is_double_slab =
                                                sky_world::placement::is_slab_name(
                                                    sky_world::placement::bare_block_name(
                                                        old_state,
                                                    ),
                                                ) && generated_blocks::state_property(
                                                    old_state, "type",
                                                ) == Some("double");
                                            let loot_seed = (bx as u64).wrapping_mul(31)
                                                ^ (by as u64).wrapping_mul(17)
                                                ^ (bz as u64)
                                                ^ (state.world.clock_snapshot().0 as u64);

                                            // 1. Crop drops (age-aware + Fortune!)
                                            if let Some(crop_drops) =
                                                sky_world::farming::crop_harvest_drops(
                                                    old_state,
                                                    fortune_lvl,
                                                    loot_seed,
                                                )
                                            {
                                                for (c_item, c_cnt) in crop_drops {
                                                    let drop_eid = state
                                                        .next_entity_id
                                                        .fetch_add(1, Ordering::Relaxed);
                                                    let drop = state.world.spawn_item_drop(
                                                        drop_eid,
                                                        c_item,
                                                        c_cnt,
                                                        [
                                                            bx as f64 + 0.5,
                                                            by as f64 + 0.25,
                                                            bz as f64 + 0.5,
                                                        ],
                                                    );
                                                    state.world.broadcast_all(
                                                        s2c::ADD_ENTITY,
                                                        encode_add_entity(
                                                            drop.entity_id,
                                                            drop.uuid,
                                                            WorldItemDrop::PROTOCOL_ENTITY_TYPE,
                                                            drop.position,
                                                            0.0,
                                                            0.0,
                                                        ),
                                                    );
                                                }
                                            } else {
                                                let dp_drops =
                                                    sky_inventory::datapack::active_datapack()
                                                        .and_then(|dp| {
                                                            dp.evaluate_block_drops(
                                                                loot_block_name,
                                                                None,
                                                                silk_touch,
                                                                fortune_lvl,
                                                                loot_seed,
                                                            )
                                                        });
                                                let (drop_item, mut drop_cnt) = if silk_touch
                                                    && let Some(self_item) =
                                                        sky_data::generated_items::by_key(
                                                            loot_block_name,
                                                        )
                                                {
                                                    (self_item.id, 1u8)
                                                } else if let Some(mut list) = dp_drops
                                                    && !list.is_empty()
                                                {
                                                    let first = list.remove(0);
                                                    (first.item_id, first.count)
                                                } else if let Some((id, base_c)) =
                                                    block_survival_drop(loot_block_name)
                                                {
                                                    let boosted =
                                                        sky_world::farming::apply_fortune_ore_count(
                                                            base_c,
                                                            loot_block_name,
                                                            fortune_lvl,
                                                            loot_seed,
                                                        );
                                                    (id, boosted)
                                                } else {
                                                    (0, 0)
                                                };
                                                if is_double_slab && drop_cnt == 1 {
                                                    drop_cnt = 2;
                                                }
                                                if drop_item > 0 && drop_cnt > 0 {
                                                    let drop_eid = state
                                                        .next_entity_id
                                                        .fetch_add(1, Ordering::Relaxed);
                                                    let drop = state.world.spawn_item_drop(
                                                        drop_eid,
                                                        drop_item,
                                                        drop_cnt,
                                                        [
                                                            bx as f64 + 0.5,
                                                            by as f64 + 0.25,
                                                            bz as f64 + 0.5,
                                                        ],
                                                    );
                                                    state.world.broadcast_all(
                                                        s2c::ADD_ENTITY,
                                                        encode_add_entity(
                                                            drop.entity_id,
                                                            drop.uuid,
                                                            WorldItemDrop::PROTOCOL_ENTITY_TYPE,
                                                            drop.position,
                                                            0.0,
                                                            0.0,
                                                        ),
                                                    );
                                                    let xp_val = sky_world::farming::ore_mining_xp(
                                                        br.name,
                                                        silk_touch,
                                                    );
                                                    if xp_val > 0 {
                                                        spawn_and_broadcast_xp_orb(
                                                            state,
                                                            [
                                                                bx as f64 + 0.5,
                                                                by as f64 + 0.5,
                                                                bz as f64 + 0.5,
                                                            ],
                                                            xp_val,
                                                        );
                                                    }
                                                }
                                            }
                                        }

                                        // Decrement tool durability (respecting Unbreaking) & apply mining exhaustion!
                                        let wear = if hardness.unwrap_or(0.0) > 0.0 {
                                            if held_is_sword { 2u16 } else { 1u16 }
                                        } else {
                                            0u16
                                        };
                                        let unb_roll = ((bx ^ by ^ bz) as u8)
                                            .wrapping_add(state.world.clock_snapshot().0 as u8);
                                        let (dur_update, hunger_sync) = state
                                            .world
                                            .mutate_player(entity_id, |p| {
                                                let d = (wear > 0)
                                                    .then(|| {
                                                        p.inventory.damage_held_item_with_roll(
                                                            wear, unb_roll,
                                                        )
                                                    })
                                                    .flatten();
                                                let h = p
                                                    .vitals
                                                    .add_exhaustion(0.005)
                                                    .then_some(p.vitals);
                                                (d, h)
                                            })
                                            .unwrap_or((None, None));
                                        if let Some((d_slot, d_st, _broke)) = dur_update {
                                            conn.send_packet(
                                                s2c::SET_PLAYER_INVENTORY,
                                                &encode_set_player_inventory_slot_full(
                                                    d_slot,
                                                    to_wire_item(&d_st),
                                                ),
                                            )
                                            .await?;
                                        }
                                        if let Some(v) = hunger_sync {
                                            conn.send_packet(
                                                s2c::SET_HEALTH,
                                                &encode_set_health(v.health, v.food, v.saturation),
                                            )
                                            .await?;
                                        }
                                    }
                                }
                            }
                        }
                        conn.send_packet(
                            s2c::BLOCK_CHANGED_ACK,
                            &encode_block_changed_ack(act.sequence),
                        )
                        .await?;
                    }
                    c2s::USE_ITEM_ON => {
                        let mut r = PacketReader::new(&payload);
                        let use_pkt = UseItemOnC2s::decode(&mut r)?;
                        if use_pkt.hand == 0 {
                            let clicked_state =
                                state.world.get_block(use_pkt.pos.0, use_pkt.pos.1, use_pkt.pos.2);
                            let clicked_name = generated_blocks::block_by_state_id(clicked_state)
                                .map(|b| b.name)
                                .unwrap_or("");
                            let clicked_bare = sky_world::placement::bare_block_name(clicked_state);
                            let is_sneaking = state
                                .world
                                .mutate_player(entity_id, |p| p.sneaking)
                                .unwrap_or(false);
                            let open_menu = if !is_sneaking {
                                match clicked_name {
                                    "minecraft:crafting_table" => Some(MenuKind::Crafting),
                                    "minecraft:chest" | "minecraft:trapped_chest" => {
                                        Some(MenuKind::Chest)
                                    }
                                    "minecraft:furnace" => Some(MenuKind::Furnace),
                                    "minecraft:smoker" => Some(MenuKind::Smoker),
                                    "minecraft:blast_furnace" => Some(MenuKind::BlastFurnace),
                                    "minecraft:brewing_stand" => Some(MenuKind::BrewingStand),
                                    "minecraft:enchanting_table" => Some(MenuKind::Enchantment),
                                    "minecraft:anvil"
                                    | "minecraft:chipped_anvil"
                                    | "minecraft:damaged_anvil" => Some(MenuKind::Anvil),
                                    "minecraft:grindstone" => Some(MenuKind::Grindstone),
                                    _ => None,
                                }
                            } else {
                                None
                            };
                            if let Some(menu) = open_menu {
                                if let Some(snap) =
                                    state.world.open_container_window(entity_id, menu, use_pkt.pos)
                                    && let Some(menu_proto_id) = snap.menu.menu_protocol_id()
                                {
                                    if matches!(snap.menu, MenuKind::Chest | MenuKind::DoubleChest)
                                    {
                                        crate::sounds::broadcast_chest_open_sound(
                                            &state.world,
                                            use_pkt.pos,
                                        );
                                    }
                                    conn.send_packet(
                                        s2c::OPEN_SCREEN,
                                        &encode_open_screen(
                                            snap.container_id,
                                            menu_proto_id,
                                            snap.menu.default_title(),
                                        ),
                                    )
                                    .await?;
                                    let wire_slots: Vec<WireItemStack<'_>> =
                                        snap.slots.iter().map(to_wire_item).collect();
                                    conn.send_packet(
                                        s2c::CONTAINER_SET_CONTENT,
                                        &encode_container_set_content_full(
                                            snap.container_id,
                                            snap.state_id,
                                            &wire_slots,
                                            WireItemStack::EMPTY,
                                        ),
                                    )
                                    .await?;
                                    if let Some(vals) = snap.furnace_data {
                                        for (prop_id, val) in vals.into_iter().enumerate() {
                                            conn.send_packet(
                                                s2c::CONTAINER_SET_DATA,
                                                &encode_container_set_data(
                                                    snap.container_id,
                                                    prop_id as i16,
                                                    val,
                                                ),
                                            )
                                            .await?;
                                        }
                                    }
                                    for (prop_id, val) in snap.extra_data {
                                        conn.send_packet(
                                            s2c::CONTAINER_SET_DATA,
                                            &encode_container_set_data(
                                                snap.container_id,
                                                prop_id,
                                                val,
                                            ),
                                        )
                                        .await?;
                                    }
                                }
                                conn.send_packet(
                                    s2c::BLOCK_CHANGED_ACK,
                                    &encode_block_changed_ack(use_pkt.sequence),
                                )
                                .await?;
                                continue;
                            } else if !is_sneaking && sky_world::placement::is_bed_name(clicked_bare)
                            {
                                let bed_pos = [
                                    use_pkt.pos.0 as f64 + 0.5,
                                    use_pkt.pos.1 as f64 + 1.0,
                                    use_pkt.pos.2 as f64 + 0.5,
                                ];
                                state.world.mutate_player(entity_id, |p| {
                                    p.bed_spawn = Some(bed_pos);
                                });
                                let (_, cur_day) = state.world.clock_snapshot();
                                if cur_day >= 12_500 {
                                    let (gt, dt) = state.world.set_day_time(1_000);
                                    state.world.set_raining(false);
                                    state.world.broadcast_all(
                                        s2c::SET_TIME,
                                        encode_set_time_26_3(gt, dt, 1.0),
                                    );
                                    state
                                        .world
                                        .broadcast_all(s2c::GAME_EVENT, encode_game_event(2, 0.0));
                                    send_chat(
                                        conn,
                                        "[Bed] Respawn point set & slept through the night until morning!",
                                    )
                                    .await?;
                                } else {
                                    send_chat(conn, "[Bed] Respawn point set!").await?;
                                }
                                conn.send_packet(
                                    s2c::BLOCK_CHANGED_ACK,
                                    &encode_block_changed_ack(use_pkt.sequence),
                                )
                                .await?;
                                continue;
                            } else if !is_sneaking
                                && let Some(toggle_edits) =
                                    sky_world::placement::toggle_interactive_block(
                                        use_pkt.pos,
                                        clicked_state,
                                        &|qx, qy, qz| state.world.get_block(qx, qy, qz),
                                    )
                            {
                                let mut door_sound_sent = false;
                                for (epos, est) in toggle_edits {
                                    if state.world.set_block(epos.0, epos.1, epos.2, est) {
                                        if !door_sound_sent {
                                            door_sound_sent = true;
                                            crate::sounds::broadcast_door_toggle_sound(
                                                &state.world,
                                                clicked_bare,
                                                est,
                                                epos,
                                            );
                                        }
                                        state.world.broadcast_all(
                                            s2c::BLOCK_UPDATE,
                                            encode_block_update(epos.0, epos.1, epos.2, est),
                                        );
                                    }
                                }
                                conn.send_packet(
                                    s2c::BLOCK_CHANGED_ACK,
                                    &encode_block_changed_ack(use_pkt.sequence),
                                )
                                .await?;
                                continue;
                            }

                            let held_stack = state
                                .world
                                .mutate_player(entity_id, |p| p.inventory.main[held_slot])
                                .unwrap_or(ItemStack::EMPTY);

                            if matches!(
                                held_stack.item_id,
                                item_id::BUCKET | item_id::WATER_BUCKET | item_id::LAVA_BUCKET
                            ) {
                                let off = sky_world::placement::face_offset(use_pkt.direction);
                                let adj_pos = (
                                    use_pkt.pos.0 + off.0,
                                    use_pkt.pos.1 + off.1,
                                    use_pkt.pos.2 + off.2,
                                );
                                apply_bucket_interaction(
                                    conn,
                                    state,
                                    entity_id,
                                    username,
                                    uuid,
                                    game_mode,
                                    held_slot,
                                    held_stack,
                                    use_pkt.pos,
                                    adj_pos,
                                    is_sneaking,
                                )
                                .await?;
                                conn.send_packet(
                                    s2c::BLOCK_CHANGED_ACK,
                                    &encode_block_changed_ack(use_pkt.sequence),
                                )
                                .await?;
                                continue;
                            } else if held_stack.item_id == item_id::GLASS_BOTTLE {
                                let off = sky_world::placement::face_offset(use_pkt.direction);
                                let adj = (
                                    use_pkt.pos.0 + off.0,
                                    use_pkt.pos.1 + off.1,
                                    use_pkt.pos.2 + off.2,
                                );
                                let hits_water = sky_world::fluids::is_water_or_waterlogged(
                                    state.world.get_block(use_pkt.pos.0, use_pkt.pos.1, use_pkt.pos.2),
                                ) || sky_world::fluids::is_water_or_waterlogged(
                                    state.world.get_block(adj.0, adj.1, adj.2),
                                );
                                if hits_water {
                                    crate::sounds::broadcast_bottle_fill_sound(
                                        &state.world,
                                        use_pkt.pos,
                                    );
                                    if let Some(inv_after) = state.world.mutate_player(entity_id, |p| {
                                        let _ = p.inventory.consume_slot(held_slot, 1);
                                        let water_bottle =
                                            ItemStack::with_potion(item_id::POTION, 1, 0);
                                        if p.inventory.main[held_slot].is_empty() {
                                            p.inventory.main[held_slot] = water_bottle;
                                        } else {
                                            let _ = p.inventory.insert(water_bottle);
                                        }
                                        p.inventory.clone()
                                    }) {
                                        sync_player_inventory(conn, &inv_after).await?;
                                    }
                                    conn.send_packet(
                                        s2c::BLOCK_CHANGED_ACK,
                                        &encode_block_changed_ack(use_pkt.sequence),
                                    )
                                    .await?;
                                    continue;
                                }
                            } else if held_stack.item_id == item_id::FLINT_AND_STEEL {
                                let off = sky_world::placement::face_offset(use_pkt.direction);
                                let fire_pos = (
                                    use_pkt.pos.0 + off.0,
                                    use_pkt.pos.1 + off.1,
                                    use_pkt.pos.2 + off.2,
                                );
                                if generated_blocks::is_air_state(
                                    state.world.get_block(fire_pos.0, fire_pos.1, fire_pos.2),
                                ) && let Some(fire_st) =
                                    generated_blocks::default_state_by_name("fire")
                                {
                                    let mut bev = BlockChangeEvent {
                                        player_username: username.to_owned(),
                                        player_uuid: uuid,
                                        pos: fire_pos,
                                        kind: BlockChangeKind::Place,
                                        new_state_id: fire_st,
                                        cancelled: false,
                                    };
                                    state.plugins.fire_block_change(&mut bev);
                                    if !bev.cancelled
                                        && state.world.set_block(
                                            fire_pos.0,
                                            fire_pos.1,
                                            fire_pos.2,
                                            fire_st,
                                        )
                                    {
                                        state.world.broadcast_all(
                                            s2c::BLOCK_UPDATE,
                                            encode_block_update(
                                                fire_pos.0,
                                                fire_pos.1,
                                                fire_pos.2,
                                                fire_st,
                                            ),
                                        );
                                        state.world.schedule_fluid_pos(
                                            fire_pos,
                                            sky_world::fluids::FIRE_TICK_DELAY,
                                        );
                                        if let Some(cpkt) = state.world.reencode_chunk_packet(
                                            ChunkPos {
                                                x: fire_pos.0.div_euclid(16),
                                                z: fire_pos.2.div_euclid(16),
                                            },
                                        ) {
                                            state
                                                .world
                                                .broadcast_all(s2c::LEVEL_CHUNK_WITH_LIGHT, cpkt);
                                        }
                                        if game_mode == GameMode::Survival
                                            && let Some(Some((slot, st, _))) =
                                                state.world.mutate_player(entity_id, |p| {
                                                    p.inventory.damage_held_item(1)
                                                })
                                        {
                                            conn.send_packet(
                                                s2c::SET_PLAYER_INVENTORY,
                                                &encode_set_player_inventory_slot_full(
                                                    slot,
                                                    to_wire_item(&st),
                                                ),
                                            )
                                            .await?;
                                        }
                                    }
                                }
                                conn.send_packet(
                                    s2c::BLOCK_CHANGED_ACK,
                                    &encode_block_changed_ack(use_pkt.sequence),
                                )
                                .await?;
                                continue;
                            }

                            // Farming: Hoe Tilling (dirt / grass_block / dirt_path -> farmland)
                            if held_stack.tool_category_and_tier().0 == ToolCategory::Hoe
                                && let Some(farmland_st) = sky_world::farming::try_till_with_hoe(
                                    use_pkt.pos,
                                    |qx, qy, qz| state.world.get_block(qx, qy, qz),
                                )
                            {
                                if state.world.set_block(
                                    use_pkt.pos.0,
                                    use_pkt.pos.1,
                                    use_pkt.pos.2,
                                    farmland_st,
                                ) {
                                    crate::sounds::broadcast_hoe_till_sound(
                                        &state.world,
                                        use_pkt.pos,
                                    );
                                    state.world.broadcast_all(
                                        s2c::BLOCK_UPDATE,
                                        encode_block_update(
                                            use_pkt.pos.0,
                                            use_pkt.pos.1,
                                            use_pkt.pos.2,
                                            farmland_st,
                                        ),
                                    );
                                    if game_mode == GameMode::Survival {
                                        let roll = (state.world.clock_snapshot().0 as u8)
                                            .wrapping_add(use_pkt.pos.0 as u8);
                                        if let Some(Some((slot, st, _))) =
                                            state.world.mutate_player(entity_id, |p| {
                                                p.inventory.damage_held_item_with_roll(1, roll)
                                            })
                                        {
                                            conn.send_packet(
                                                s2c::SET_PLAYER_INVENTORY,
                                                &encode_set_player_inventory_slot_full(
                                                    slot,
                                                    to_wire_item(&st),
                                                ),
                                            )
                                            .await?;
                                        }
                                    }
                                }
                                conn.send_packet(
                                    s2c::BLOCK_CHANGED_ACK,
                                    &encode_block_changed_ack(use_pkt.sequence),
                                )
                                .await?;
                                continue;
                            }

                            // Farming: Bone Meal crop growth acceleration
                            if held_stack.item_id == item_id::BONE_MEAL {
                                let rng = (state.world.clock_snapshot().0 as u64)
                                    ^ (use_pkt.pos.0 as u64).wrapping_mul(31)
                                    ^ (use_pkt.pos.2 as u64).wrapping_mul(17);
                                if let Some(grown_st) =
                                    sky_world::farming::apply_bone_meal_to_crop(clicked_state, rng)
                                {
                                    if state.world.set_block(
                                        use_pkt.pos.0,
                                        use_pkt.pos.1,
                                        use_pkt.pos.2,
                                        grown_st,
                                    ) {
                                        crate::sounds::broadcast_bone_meal_sound(
                                            &state.world,
                                            use_pkt.pos,
                                        );
                                        state.world.broadcast_all(
                                            s2c::BLOCK_UPDATE,
                                            encode_block_update(
                                                use_pkt.pos.0,
                                                use_pkt.pos.1,
                                                use_pkt.pos.2,
                                                grown_st,
                                            ),
                                        );
                                        state.world.broadcast_all(
                                            s2c::LEVEL_EVENT,
                                            encode_level_event(1505, use_pkt.pos, 15, false),
                                        );
                                        if game_mode == GameMode::Survival
                                            && let Some(Some(after)) =
                                                state.world.mutate_player(entity_id, |p| {
                                                    p.inventory.consume_slot(held_slot, 1)
                                                })
                                        {
                                            conn.send_packet(
                                                s2c::SET_PLAYER_INVENTORY,
                                                &encode_set_player_inventory_slot_full(
                                                    held_slot,
                                                    to_wire_item(&after),
                                                ),
                                            )
                                            .await?;
                                        }
                                    }
                                    conn.send_packet(
                                        s2c::BLOCK_CHANGED_ACK,
                                        &encode_block_changed_ack(use_pkt.sequence),
                                    )
                                    .await?;
                                    continue;
                                }
                            }

                            // Farming: Planting crop seeds (wheat_seeds / carrot / potato / beetroot_seeds) on farmland
                            if let Some((plant_pos, crop_st)) = sky_world::farming::try_plant_crop(
                                held_stack.item_id,
                                use_pkt.pos,
                                use_pkt.direction,
                                |qx, qy, qz| state.world.get_block(qx, qy, qz),
                            ) {
                                if state.world.set_block(
                                    plant_pos.0,
                                    plant_pos.1,
                                    plant_pos.2,
                                    crop_st,
                                ) {
                                    crate::sounds::broadcast_crop_plant_sound(
                                        &state.world,
                                        plant_pos,
                                    );
                                    state.world.broadcast_all(
                                        s2c::BLOCK_UPDATE,
                                        encode_block_update(
                                            plant_pos.0,
                                            plant_pos.1,
                                            plant_pos.2,
                                            crop_st,
                                        ),
                                    );
                                    if game_mode == GameMode::Survival
                                        && let Some(Some(after)) =
                                            state.world.mutate_player(entity_id, |p| {
                                                p.inventory.consume_slot(held_slot, 1)
                                            })
                                    {
                                        conn.send_packet(
                                            s2c::SET_PLAYER_INVENTORY,
                                            &encode_set_player_inventory_slot_full(
                                                held_slot,
                                                to_wire_item(&after),
                                            ),
                                        )
                                        .await?;
                                    }
                                }
                                conn.send_packet(
                                    s2c::BLOCK_CHANGED_ACK,
                                    &encode_block_changed_ack(use_pkt.sequence),
                                )
                                .await?;
                                continue;
                            }

                            if held_stack.item_id == item_id::FISHING_ROD {
                                handle_fishing_rod_use(
                                    conn,
                                    state,
                                    entity_id,
                                    player_pos,
                                    player_yaw,
                                    player_pitch,
                                    game_mode,
                                    held_slot,
                                )
                                .await?;
                                conn.send_packet(
                                    s2c::BLOCK_CHANGED_ACK,
                                    &encode_block_changed_ack(use_pkt.sequence),
                                )
                                .await?;
                                continue;
                            }

                            if let Some(vkind) = VehicleKind::from_item_id(held_stack.item_id) {
                                let clicked_st = state.world.get_block(
                                    use_pkt.pos.0,
                                    use_pkt.pos.1,
                                    use_pkt.pos.2,
                                );
                                let on_rail = vkind.is_minecart()
                                    && generated_blocks::block_by_state_id(clicked_st)
                                        .map(|b| {
                                            sky_world::placement::is_rail_name(
                                                b.name.strip_prefix("minecraft:").unwrap_or(b.name),
                                            )
                                        })
                                        .unwrap_or(false);
                                let vpos = if on_rail {
                                    [
                                        f64::from(use_pkt.pos.0) + 0.5,
                                        f64::from(use_pkt.pos.1) + 0.0625,
                                        f64::from(use_pkt.pos.2) + 0.5,
                                    ]
                                } else {
                                    let (dx, dy, dz) = match use_pkt.direction {
                                        0 => (0, -1, 0),
                                        1 => (0, 1, 0),
                                        2 => (0, 0, -1),
                                        3 => (0, 0, 1),
                                        4 => (-1, 0, 0),
                                        _ => (1, 0, 0),
                                    };
                                    [
                                        f64::from(use_pkt.pos.0 + dx) + 0.5,
                                        f64::from(use_pkt.pos.1 + dy) + 0.05,
                                        f64::from(use_pkt.pos.2 + dz) + 0.5,
                                    ]
                                };
                                let vid = state.next_entity_id.fetch_add(1, Ordering::Relaxed);
                                let veh = state.world.spawn_vehicle(
                                    vid,
                                    vkind,
                                    vpos,
                                    player_yaw.rem_euclid(360.0),
                                );
                                state.world.broadcast_all(
                                    s2c::ADD_ENTITY,
                                    encode_add_entity(
                                        veh.entity_id,
                                        veh.uuid,
                                        veh.kind.protocol_entity_type(),
                                        veh.position,
                                        veh.yaw_deg,
                                        0.0,
                                    ),
                                );
                                if game_mode == GameMode::Survival
                                    && let Some(Some(after)) =
                                        state.world.mutate_player(entity_id, |p| {
                                            p.inventory.consume_slot(held_slot, 1)
                                        })
                                {
                                    conn.send_packet(
                                        s2c::SET_PLAYER_INVENTORY,
                                        &encode_set_player_inventory_slot_full(
                                            held_slot,
                                            to_wire_item(&after),
                                        ),
                                    )
                                    .await?;
                                }
                                conn.send_packet(
                                    s2c::BLOCK_CHANGED_ACK,
                                    &encode_block_changed_ack(use_pkt.sequence),
                                )
                                .await?;
                                continue;
                            }

                            let place_item_key: Option<&str> = held_stack
                                .key()
                                .filter(|&k| {
                                    generated_blocks::block_by_name(k).is_some()
                                        || matches!(
                                            k.strip_prefix("minecraft:").unwrap_or(k),
                                            "torch" | "soul_torch" | "redstone_torch"
                                        )
                                })
                                .or_else(|| {
                                    (game_mode == GameMode::Creative).then(|| {
                                        generated_blocks::block_by_state_id(HOTBAR_BLOCKS[held_slot])
                                            .map(|b| b.name)
                                            .unwrap_or("minecraft:stone")
                                    })
                                });

                            if let Some(item_key) = place_item_key {
                                if let Some(edits) = sky_world::placement::resolve_block_placement(
                                    sky_world::placement::PlacementRequest {
                                        item_key,
                                        clicked_pos: use_pkt.pos,
                                        face_direction: use_pkt.direction,
                                        cursor: use_pkt.cursor,
                                        player_yaw_deg: player_yaw,
                                        player_pitch_deg: player_pitch,
                                        sneaking: is_sneaking,
                                    },
                                    &|qx, qy, qz| state.world.get_block(qx, qy, qz),
                                )
                                    && let Some(&(primary_pos, primary_state)) = edits.first()
                                {
                                    let mut bev = BlockChangeEvent {
                                        player_username: username.to_owned(),
                                        player_uuid: uuid,
                                        pos: primary_pos,
                                        kind: BlockChangeKind::Place,
                                        new_state_id: primary_state,
                                        cancelled: false,
                                    };
                                    state.plugins.fire_block_change(&mut bev);
                                    if !bev.cancelled {
                                        let mut applied_any = false;
                                        let mut relight_chunks = HashSet::new();
                                        for (epos, est) in edits {
                                            if state.world.set_block(epos.0, epos.1, epos.2, est) {
                                                if !applied_any {
                                                    crate::sounds::broadcast_block_place_sound(
                                                        &state.world,
                                                        est,
                                                        epos,
                                                    );
                                                }
                                                applied_any = true;
                                                state.world.broadcast_all(
                                                    s2c::BLOCK_UPDATE,
                                                    encode_block_update(epos.0, epos.1, epos.2, est),
                                                );
                                                state.world.schedule_fluid_and_neighbors(epos);
                                                if sky_world::lighting::block_emission(est) > 0 {
                                                    relight_chunks.insert(ChunkPos {
                                                        x: epos.0.div_euclid(16),
                                                        z: epos.2.div_euclid(16),
                                                    });
                                                }
                                            }
                                        }
                                        for cpos in relight_chunks {
                                            if let Some(cpkt) =
                                                state.world.reencode_chunk_packet(cpos)
                                            {
                                                state
                                                    .world
                                                    .broadcast_all(s2c::LEVEL_CHUNK_WITH_LIGHT, cpkt);
                                            }
                                        }
                                        if applied_any
                                            && game_mode == GameMode::Survival
                                            && let Some(Some(after)) =
                                                state.world.mutate_player(entity_id, |p| {
                                                    p.inventory.consume_slot(held_slot, 1)
                                                })
                                        {
                                            conn.send_packet(
                                                s2c::SET_PLAYER_INVENTORY,
                                                &encode_set_player_inventory_slot_full(
                                                    held_slot,
                                                    to_wire_item(&after),
                                                ),
                                            )
                                            .await?;
                                        }
                                    }
                                }
                            } else if let Some((pts, sat)) = held_stack.food_nutrition()
                                && let Some(Some((vitals, after))) =
                                    state.world.mutate_player(entity_id, |p| {
                                        if p.vitals.eat_food(pts, sat) {
                                            let s = p.inventory.consume_slot(held_slot, 1)?;
                                            Some((p.vitals, s))
                                        } else {
                                            None
                                        }
                                    })
                            {
                                crate::sounds::broadcast_eat_sound(&state.world, entity_id);
                                conn.send_packet(
                                    s2c::SET_HEALTH,
                                    &encode_set_health(
                                        vitals.health,
                                        vitals.food,
                                        vitals.saturation,
                                    ),
                                )
                                .await?;
                                conn.send_packet(
                                    s2c::SET_PLAYER_INVENTORY,
                                    &encode_set_player_inventory_slot_full(
                                        held_slot,
                                        to_wire_item(&after),
                                    ),
                                )
                                .await?;
                            }
                        }
                        conn.send_packet(
                            s2c::BLOCK_CHANGED_ACK,
                            &encode_block_changed_ack(use_pkt.sequence),
                        )
                        .await?;
                    }
                    c2s::CONTAINER_CLICK => {
                        let mut r = PacketReader::new(&payload);
                        let click = decode_container_click(&mut r)?;
                        if let Some(mode) = ClickMode::from_i32(click.mode) {
                            if let Some((res, equip_upd)) = state.world.apply_mount_click(
                                entity_id,
                                click.container_id,
                                click.slot_num,
                                click.button_num,
                                mode,
                            ) {
                                let wire_slots: Vec<WireItemStack<'_>> =
                                    res.slots.iter().map(to_wire_item).collect();
                                conn.send_packet(
                                    s2c::CONTAINER_SET_CONTENT,
                                    &encode_container_set_content_full(
                                        click.container_id,
                                        res.state_id,
                                        &wire_slots,
                                        to_wire_item(&res.carried),
                                    ),
                                )
                                .await?;
                                if let Some((meid, saddle, armor)) = equip_upd {
                                    let s_item = if saddle {
                                        ItemStack::new(item_id::SADDLE, 1)
                                    } else {
                                        ItemStack::EMPTY
                                    };
                                    let a_item = if armor > 0 {
                                        ItemStack::new(armor, 1)
                                    } else {
                                        ItemStack::EMPTY
                                    };
                                    state.world.broadcast_all(
                                        s2c::SET_EQUIPMENT,
                                        encode_set_equipment(
                                            meid,
                                            &[
                                                (7, to_wire_item(&s_item)),
                                                (6, to_wire_item(&a_item)),
                                            ],
                                        ),
                                    );
                                    if saddle {
                                        crate::sounds::broadcast_horse_saddle_sound(
                                            &state.world,
                                            meid,
                                        );
                                    }
                                    if armor > 0 {
                                        crate::sounds::broadcast_horse_armor_sound(
                                            &state.world,
                                            meid,
                                        );
                                    }
                                }
                            } else if let Some(res) = state.world.apply_player_container_click(
                                entity_id,
                                click.container_id,
                                click.slot_num,
                                click.button_num,
                                mode,
                            )
                        {
                            let wire_slots: Vec<WireItemStack<'_>> =
                                res.slots.iter().map(to_wire_item).collect();
                            conn.send_packet(
                                s2c::CONTAINER_SET_CONTENT,
                                &encode_container_set_content_full(
                                    click.container_id,
                                    res.state_id,
                                    &wire_slots,
                                    to_wire_item(&res.carried),
                                ),
                            )
                            .await?;
                            for (prop_id, val) in res.extra_data {
                                conn.send_packet(
                                    s2c::CONTAINER_SET_DATA,
                                    &encode_container_set_data(click.container_id, prop_id, val),
                                )
                                .await?;
                            }
                            if let Some(v) = res.xp_vitals {
                                conn.send_packet(
                                    s2c::SET_EXPERIENCE,
                                    &encode_set_experience(v.xp_progress, v.xp_level, v.total_xp),
                                )
                                .await?;
                            }
                            if let Some((orb_pos, xp_val)) = res.spawn_xp_orb {
                                spawn_and_broadcast_xp_orb(state, orb_pos, xp_val);
                            }
                            if let Some(gpos) = res.grindstone_used {
                                crate::sounds::broadcast_grindstone_sound(&state.world, gpos);
                            }
                            if let Some((apos, maybe_degraded)) = res.anvil_used {
                                if let Some(next_st) = maybe_degraded {
                                    state.world.set_block(apos.0, apos.1, apos.2, next_st);
                                    state.world.broadcast_all(
                                        s2c::BLOCK_UPDATE,
                                        encode_block_update(apos.0, apos.1, apos.2, next_st),
                                    );
                                    if next_st == generated_blocks::default_state::AIR {
                                        crate::sounds::broadcast_anvil_destroy_sound(
                                            &state.world,
                                            apos,
                                        );
                                        conn.send_packet(
                                            s2c::CONTAINER_CLOSE,
                                            &encode_container_close(click.container_id),
                                        )
                                        .await?;
                                        let (_, maybe_inv) =
                                            state.world.close_player_container(entity_id);
                                        if let Some(inv_after) = maybe_inv {
                                            sync_player_inventory(conn, &inv_after).await?;
                                        }
                                    } else {
                                        crate::sounds::broadcast_anvil_use_sound(
                                            &state.world,
                                            apos,
                                        );
                                    }
                                } else {
                                    crate::sounds::broadcast_anvil_use_sound(&state.world, apos);
                                }
                            }
                            for dropped in res.drops {
                                if !dropped.is_empty() {
                                    let drop_eid =
                                        state.next_entity_id.fetch_add(1, Ordering::Relaxed);
                                    let yaw_r = player_yaw.to_radians() as f64;
                                    let dpos = [
                                        player_pos[0] - yaw_r.sin() * 1.4,
                                        player_pos[1] + 1.2,
                                        player_pos[2] + yaw_r.cos() * 1.4,
                                    ];
                                    let drop = state.world.spawn_item_drop(
                                        drop_eid,
                                        dropped.item_id,
                                        dropped.count,
                                        dpos,
                                    );
                                    state.world.broadcast_all(
                                        s2c::ADD_ENTITY,
                                        encode_add_entity(
                                            drop.entity_id,
                                            drop.uuid,
                                            WorldItemDrop::PROTOCOL_ENTITY_TYPE,
                                            drop.position,
                                            0.0,
                                            0.0,
                                        ),
                                    );
                                }
                            }
                            }
                        }
                    }
                    c2s::CONTAINER_BUTTON_CLICK => {
                        let mut r = PacketReader::new(&payload);
                        let (cid, button_id) = decode_container_button_click(&mut r)?;
                        if let Some(res) =
                            state
                                .world
                                .apply_enchant_button_click(entity_id, cid, button_id)
                        {
                            crate::sounds::broadcast_enchant_sound(&state.world, res.table_pos);
                            let wire_slots: Vec<WireItemStack<'_>> =
                                res.slots.iter().map(to_wire_item).collect();
                            conn.send_packet(
                                s2c::CONTAINER_SET_CONTENT,
                                &encode_container_set_content_full(
                                    res.container_id,
                                    res.state_id,
                                    &wire_slots,
                                    to_wire_item(&res.carried),
                                ),
                            )
                            .await?;
                            for (prop_id, val) in res.extra_data {
                                conn.send_packet(
                                    s2c::CONTAINER_SET_DATA,
                                    &encode_container_set_data(res.container_id, prop_id, val),
                                )
                                .await?;
                            }
                            conn.send_packet(
                                s2c::SET_EXPERIENCE,
                                &encode_set_experience(
                                    res.vitals.xp_progress,
                                    res.vitals.xp_level,
                                    res.vitals.total_xp,
                                ),
                            )
                            .await?;
                        }
                    }
                    c2s::RENAME_ITEM => {
                        let mut r = PacketReader::new(&payload);
                        let new_name = decode_rename_item(&mut r)?;
                        if let Some(res) = state.world.apply_anvil_rename(entity_id, &new_name) {
                            conn.send_packet(
                                s2c::CONTAINER_SET_SLOT,
                                &encode_container_set_slot_full(
                                    res.container_id,
                                    res.state_id,
                                    2,
                                    to_wire_item(&res.output_slot),
                                ),
                            )
                            .await?;
                            conn.send_packet(
                                s2c::CONTAINER_SET_DATA,
                                &encode_container_set_data(res.container_id, 0, res.cost),
                            )
                            .await?;
                        }
                    }
                    c2s::INTERACT => {
                        let mut r = PacketReader::new(&payload);
                        let (target_eid, hand, secondary) = decode_interact_entity(&mut r)?;
                        if hand == 0 {
                            let rng = (state.world.clock_snapshot().0 as u64)
                                ^ (target_eid as u64).wrapping_mul(37);
                            if let Some(res) =
                                state
                                    .world
                                    .interact_mob(entity_id, target_eid, secondary, rng)
                            {
                                match res {
                                    MobInteractOutcome::ShearedSheep {
                                        mob_id,
                                        mob_pos,
                                        wool_count,
                                        updated_held,
                                    } => {
                                        crate::sounds::broadcast_sheep_shear_sound(
                                            &state.world,
                                            mob_id,
                                        );
                                        state.world.broadcast_all(
                                            s2c::SET_ENTITY_DATA,
                                            encode_entity_metadata_ageable(
                                                mob_id,
                                                false,
                                                Some(true),
                                            ),
                                        );
                                        let drop_eid =
                                            state.next_entity_id.fetch_add(1, Ordering::Relaxed);
                                        let drop = state.world.spawn_item_drop(
                                            drop_eid,
                                            item_id::WHITE_WOOL,
                                            wool_count,
                                            [mob_pos[0], mob_pos[1] + 0.5, mob_pos[2]],
                                        );
                                        state.world.broadcast_all(
                                            s2c::ADD_ENTITY,
                                            encode_add_entity(
                                                drop.entity_id,
                                                drop.uuid,
                                                WorldItemDrop::PROTOCOL_ENTITY_TYPE,
                                                drop.position,
                                                0.0,
                                                0.0,
                                            ),
                                        );
                                        if let Some((slot, st)) = updated_held {
                                            conn.send_packet(
                                                s2c::SET_PLAYER_INVENTORY,
                                                &encode_set_player_inventory_slot_full(
                                                    slot,
                                                    to_wire_item(&st),
                                                ),
                                            )
                                            .await?;
                                        }
                                    }
                                    MobInteractOutcome::EnteredLove {
                                        mob_id,
                                        updated_held: (slot, st),
                                    } => {
                                        state.world.broadcast_all(
                                            s2c::ENTITY_EVENT,
                                            encode_entity_event(mob_id, 18), // Love hearts
                                        );
                                        conn.send_packet(
                                            s2c::SET_PLAYER_INVENTORY,
                                            &encode_set_player_inventory_slot_full(
                                                slot,
                                                to_wire_item(&st),
                                            ),
                                        )
                                        .await?;
                                    }
                                    MobInteractOutcome::FedBaby {
                                        mob_id,
                                        grew_up,
                                        sheared_opt,
                                        updated_held: (slot, st),
                                    } => {
                                        if grew_up {
                                            state.world.broadcast_all(
                                                s2c::SET_ENTITY_DATA,
                                                encode_entity_metadata_ageable(
                                                    mob_id,
                                                    false,
                                                    sheared_opt,
                                                ),
                                            );
                                        }
                                        conn.send_packet(
                                            s2c::SET_PLAYER_INVENTORY,
                                            &encode_set_player_inventory_slot_full(
                                                slot,
                                                to_wire_item(&st),
                                            ),
                                        )
                                        .await?;
                                    }
                                    MobInteractOutcome::TamedEquine {
                                        mob_id,
                                        kind,
                                        variant,
                                        tamed,
                                        has_chest,
                                        updated_held,
                                    } => {
                                        state.world.broadcast_all(
                                            s2c::ENTITY_EVENT,
                                            encode_entity_event(mob_id, if tamed { 7 } else { 6 }),
                                        );
                                        if tamed {
                                            state.world.broadcast_all(
                                                s2c::SET_ENTITY_DATA,
                                                encode_horse_metadata(
                                                    mob_id,
                                                    false,
                                                    true,
                                                    (kind == MobKind::Horse).then_some(variant),
                                                    has_chest,
                                                ),
                                            );
                                        }
                                        if let Some((slot, st)) = updated_held {
                                            conn.send_packet(
                                                s2c::SET_PLAYER_INVENTORY,
                                                &encode_set_player_inventory_slot_full(
                                                    slot,
                                                    to_wire_item(&st),
                                                ),
                                            )
                                            .await?;
                                        }
                                    }
                                    MobInteractOutcome::EquippedMount {
                                        mob_id,
                                        kind,
                                        variant,
                                        tamed,
                                        has_chest,
                                        saddle,
                                        armor_item,
                                        updated_held: (slot, st),
                                    } => {
                                        conn.send_packet(
                                            s2c::SET_PLAYER_INVENTORY,
                                            &encode_set_player_inventory_slot_full(
                                                slot,
                                                to_wire_item(&st),
                                            ),
                                        )
                                        .await?;
                                        state.world.broadcast_all(
                                            s2c::SET_ENTITY_DATA,
                                            encode_horse_metadata(
                                                mob_id,
                                                false,
                                                tamed,
                                                (kind == MobKind::Horse).then_some(variant),
                                                has_chest,
                                            ),
                                        );
                                        let s_item = if saddle {
                                            ItemStack::new(item_id::SADDLE, 1)
                                        } else {
                                            ItemStack::EMPTY
                                        };
                                        let a_item = if armor_item > 0 {
                                            ItemStack::new(armor_item, 1)
                                        } else {
                                            ItemStack::EMPTY
                                        };
                                        state.world.broadcast_all(
                                            s2c::SET_EQUIPMENT,
                                            encode_set_equipment(
                                                mob_id,
                                                &[
                                                    (7, to_wire_item(&s_item)),
                                                    (6, to_wire_item(&a_item)),
                                                ],
                                            ),
                                        );
                                        if saddle {
                                            crate::sounds::broadcast_horse_saddle_sound(
                                                &state.world,
                                                mob_id,
                                            );
                                        }
                                        if armor_item > 0 {
                                            crate::sounds::broadcast_horse_armor_sound(
                                                &state.world,
                                                mob_id,
                                            );
                                        }
                                    }
                                    MobInteractOutcome::MountedEntity {
                                        vehicle_id,
                                        passengers,
                                        pos,
                                        yaw: _,
                                    } => {
                                        player_pos = [pos[0], pos[1] + 0.35, pos[2]];
                                        state.world.broadcast_all(
                                            s2c::SET_PASSENGERS,
                                            encode_set_passengers(vehicle_id, &passengers),
                                        );
                                    }
                                    MobInteractOutcome::OpenMountInventory { mount_eid } => {
                                        if let Some(snap) =
                                            state.world.open_mount_screen(entity_id, mount_eid)
                                        {
                                            conn.send_packet(
                                                s2c::MOUNT_SCREEN_OPEN,
                                                &encode_mount_screen_open(
                                                    snap.container_id,
                                                    snap.columns,
                                                    snap.entity_id,
                                                ),
                                            )
                                            .await?;
                                            let wire: Vec<WireItemStack<'_>> =
                                                snap.slots.iter().map(to_wire_item).collect();
                                            conn.send_packet(
                                                s2c::CONTAINER_SET_CONTENT,
                                                &encode_container_set_content_full(
                                                    snap.container_id,
                                                    snap.state_id,
                                                    &wire,
                                                    to_wire_item(&ItemStack::EMPTY),
                                                ),
                                            )
                                            .await?;
                                        }
                                    }
                                    MobInteractOutcome::LeashedMob {
                                        mob_id,
                                        holder_eid,
                                        updated_held,
                                    } => {
                                        state.world.broadcast_all(
                                            s2c::SET_ENTITY_LINK,
                                            encode_set_entity_link(mob_id, holder_eid),
                                        );
                                        if let Some((slot, st)) = updated_held {
                                            conn.send_packet(
                                                s2c::SET_PLAYER_INVENTORY,
                                                &encode_set_player_inventory_slot_full(
                                                    slot,
                                                    to_wire_item(&st),
                                                ),
                                            )
                                            .await?;
                                        }
                                    }
                                }
                            }
                        }
                    }
                    c2s::CONTAINER_CLOSE => {
                        let mut r = PacketReader::new(&payload);
                        let _cid = decode_container_close(&mut r)?;
                        let (overflow, maybe_inv) = state.world.close_player_container(entity_id);
                        if let Some(inv_after) = maybe_inv {
                            sync_player_inventory(conn, &inv_after).await?;
                        }
                        for dropped in overflow {
                            if !dropped.is_empty() {
                                let drop_eid = state.next_entity_id.fetch_add(1, Ordering::Relaxed);
                                let drop = state.world.spawn_item_drop(
                                    drop_eid,
                                    dropped.item_id,
                                    dropped.count,
                                    [player_pos[0], player_pos[1] + 1.0, player_pos[2]],
                                );
                                state.world.broadcast_all(
                                    s2c::ADD_ENTITY,
                                    encode_add_entity(
                                        drop.entity_id,
                                        drop.uuid,
                                        WorldItemDrop::PROTOCOL_ENTITY_TYPE,
                                        drop.position,
                                        0.0,
                                        0.0,
                                    ),
                                );
                            }
                        }
                    }
                    c2s::PLACE_RECIPE => {
                        let mut r = PacketReader::new(&payload);
                        let (cid, recipe_id, use_max) = decode_place_recipe(&mut r)?;
                        if let Some((snap, inv_after)) =
                            state
                                .world
                                .apply_place_recipe(entity_id, cid, recipe_id, use_max)
                        {
                            let wire_slots: Vec<WireItemStack<'_>> =
                                snap.slots.iter().map(to_wire_item).collect();
                            conn.send_packet(
                                s2c::CONTAINER_SET_CONTENT,
                                &encode_container_set_content_full(
                                    snap.container_id,
                                    snap.state_id,
                                    &wire_slots,
                                    WireItemStack::EMPTY,
                                ),
                            )
                            .await?;
                            sync_player_inventory(conn, &inv_after).await?;
                        } else if let Some(display) = recipe_display_by_id(recipe_id) {
                            conn.send_packet(
                                s2c::PLACE_GHOST_RECIPE,
                                &encode_place_ghost_recipe(cid, &display),
                            )
                            .await?;
                        }
                    }
                    c2s::RECIPE_BOOK_CHANGE_SETTINGS => {
                        let mut r = PacketReader::new(&payload);
                        let _ = decode_recipe_book_change_settings(&mut r)?;
                    }
                    c2s::RECIPE_BOOK_SEEN_RECIPE => {
                        let mut r = PacketReader::new(&payload);
                        let _ = decode_recipe_book_seen_recipe(&mut r)?;
                    }
                    c2s::CHAT => {
                        let mut r = PacketReader::new(&payload);
                        let msg = decode_chat_message(&mut r)?;
                        if !msg.trim().is_empty() {
                            let mut cev = ChatEvent {
                                sender_username: username.to_owned(),
                                sender_uuid: uuid,
                                message: msg,
                                cancelled: false,
                            };
                            state.plugins.fire_chat(&mut cev);
                            if !cev.cancelled {
                                info!(%username, message = %cev.message, "chat");
                                state.world.broadcast_all(
                                    s2c::SYSTEM_CHAT,
                                    encode_system_chat(
                                        &format!("<{username}> {}", cev.message),
                                        false,
                                    ),
                                );
                            }
                        }
                    }
                    c2s::CHAT_COMMAND => {
                        let mut r = PacketReader::new(&payload);
                        let cmd = decode_chat_command(&mut r)?;
                        info!(%username, command = %cmd, "command");
                        execute_command(
                            &cmd,
                            conn,
                            username,
                            uuid,
                            entity_id,
                            &mut player_pos,
                            &mut game_mode,
                            &mut next_tp_id,
                            state,
                        )
                        .await?;
                    }
                    c2s::MOVE_VEHICLE => {
                        let mut r = PacketReader::new(&payload);
                        let (vpos, vyaw, _vxrot, _on_ground) = decode_move_vehicle(&mut r)?;
                        if let Some((vid, pos, yaw)) =
                            state.world.move_vehicle_by_rider(entity_id, vpos, vyaw)
                        {
                            player_pos = [pos[0], pos[1] + 0.35, pos[2]];
                            state.world.broadcast_others(
                                entity_id,
                                s2c::TELEPORT_ENTITY,
                                encode_teleport_entity(vid, pos, yaw, 0.0, true),
                            );
                        }
                    }
                    c2s::PADDLE_BOAT => {
                        let mut r = PacketReader::new(&payload);
                        let (left, right) = decode_paddle_boat(&mut r)?;
                        if let Some((vid, l, r)) = state.world.set_boat_paddles(entity_id, left, right)
                        {
                            state.world.broadcast_others(
                                entity_id,
                                s2c::SET_ENTITY_DATA,
                                encode_boat_metadata(vid, l, r),
                            );
                        }
                    }
                    c2s::PLAYER_COMMAND => {
                        let mut r = PacketReader::new(&payload);
                        let (_eid, action, data) = decode_player_command(&mut r)?;
                        match action {
                            player_command_action::OPEN_INVENTORY => {
                                if let Some(Some(mount_eid)) =
                                    state.world.mutate_player(entity_id, |p| p.riding_entity_id)
                                    && let Some(snap) =
                                        state.world.open_mount_screen(entity_id, mount_eid)
                                {
                                    conn.send_packet(
                                        s2c::MOUNT_SCREEN_OPEN,
                                        &encode_mount_screen_open(
                                            snap.container_id,
                                            snap.columns,
                                            snap.entity_id,
                                        ),
                                    )
                                    .await?;
                                    let wire: Vec<WireItemStack<'_>> =
                                        snap.slots.iter().map(to_wire_item).collect();
                                    conn.send_packet(
                                        s2c::CONTAINER_SET_CONTENT,
                                        &encode_container_set_content_full(
                                            snap.container_id,
                                            snap.state_id,
                                            &wire,
                                            to_wire_item(&ItemStack::EMPTY),
                                        ),
                                    )
                                    .await?;
                                }
                            }
                            player_command_action::START_RIDING_JUMP => {
                                if data > 0
                                    && let Some(Some(_mount_eid)) =
                                        state.world.mutate_player(entity_id, |p| p.riding_entity_id)
                                {
                                    let boost = (f64::from(data.min(100)) / 100.0) * 0.45;
                                    let mut jump_pos = player_pos;
                                    jump_pos[1] += boost;
                                    if let Some((vid, pos, yaw)) = state
                                        .world
                                        .move_vehicle_by_rider(entity_id, jump_pos, player_yaw)
                                    {
                                        player_pos = [pos[0], pos[1] + 0.35, pos[2]];
                                        state.world.broadcast_all(
                                            s2c::TELEPORT_ENTITY,
                                            encode_teleport_entity(vid, pos, yaw, 0.0, false),
                                        );
                                    }
                                }
                            }
                            _ => {}
                        }
                    }
                    c2s::KEEP_ALIVE
                    | c2s::MOVE_PLAYER_STATUS_ONLY
                    | c2s::CLIENT_TICK_END
                    | c2s::PLAYER_LOADED
                    | c2s::CHUNK_BATCH_RECEIVED
                    | c2s::CLIENT_INFORMATION
                    | c2s::CUSTOM_PAYLOAD => {}
                    other => {
                        debug!(%username, pkt_id = other, "ignoring unhandled Play packet");
                    }
                }
            }
        }
    }
}

#[allow(clippy::too_many_arguments)]
async fn handle_fishing_rod_use(
    conn: &mut FramedConnection,
    state: &SharedServerState,
    entity_id: i32,
    player_pos: [f64; 3],
    yaw_deg: f32,
    pitch_deg: f32,
    game_mode: GameMode,
    held_slot: usize,
) -> Result<()> {
    use sky_protocol::generated_packets::play::clientbound as s2c;
    let rng = (state.world.clock_snapshot().0 as u64)
        ^ (entity_id as u64).wrapping_mul(1103515245)
        ^ 0x9E37_79B9_7F4A_7C15;
    if let Some((hook, maybe_loot)) = state.world.reel_fishing_hook(entity_id, rng) {
        state.world.broadcast_all(
            s2c::REMOVE_ENTITIES,
            encode_remove_entities(&[hook.entity_id]),
        );
        crate::sounds::broadcast_fishing_retrieve_sound(&state.world, entity_id);
        if let Some((loot_id, cnt, xp)) = maybe_loot {
            if let Some(inv_after) = state.world.mutate_player(entity_id, |p| {
                let rem = p.inventory.insert(ItemStack::new(loot_id, cnt));
                if game_mode != GameMode::Creative {
                    let roll = (rng as u8).wrapping_add(held_slot as u8);
                    let _ = p.inventory.damage_held_item_with_roll(1, roll);
                }
                (rem, p.inventory.clone())
            }) {
                sync_player_inventory(conn, &inv_after.1).await?;
                if !inv_after.0.is_empty() {
                    let drop_eid = state.next_entity_id.fetch_add(1, Ordering::Relaxed);
                    let drop = state.world.spawn_item_drop(
                        drop_eid,
                        inv_after.0.item_id,
                        inv_after.0.count,
                        [player_pos[0], player_pos[1] + 0.5, player_pos[2]],
                    );
                    state.world.broadcast_all(
                        s2c::ADD_ENTITY,
                        encode_add_entity(
                            drop.entity_id,
                            drop.uuid,
                            WorldItemDrop::PROTOCOL_ENTITY_TYPE,
                            drop.position,
                            0.0,
                            0.0,
                        ),
                    );
                }
            }
            spawn_and_broadcast_xp_orb(state, player_pos, xp);
        }
        return Ok(());
    }

    let lure_lvl = state
        .world
        .mutate_player(entity_id, |p| {
            p.inventory.held_stack().enchantment_level(ench_id::LURE)
        })
        .unwrap_or(0);
    let hook_id = state.next_entity_id.fetch_add(1, Ordering::Relaxed);
    let eye = [player_pos[0], player_pos[1] + 1.62, player_pos[2]];
    let hook = state
        .world
        .spawn_fishing_hook(hook_id, entity_id, eye, yaw_deg, pitch_deg, lure_lvl);
    state.world.broadcast_all(
        s2c::ADD_ENTITY,
        encode_add_entity(
            hook.entity_id,
            hook.uuid,
            WorldFishingHook::PROTOCOL_ENTITY_TYPE,
            hook.position,
            hook.yaw_deg,
            hook.pitch_deg,
        ),
    );
    state.world.broadcast_all(
        s2c::SET_ENTITY_DATA,
        encode_fishing_hook_metadata(hook.entity_id, hook.hooked_entity_id, hook.is_biting()),
    );
    crate::sounds::broadcast_fishing_cast_sound(&state.world, entity_id);
    Ok(())
}

#[allow(clippy::too_many_arguments)]
async fn apply_player_move_updates(
    conn: &mut FramedConnection,
    state: &SharedServerState,
    entity_id: i32,
    username: &str,
    player_pos: [f64; 3],
    player_yaw: f32,
    player_pitch: f32,
    on_ground: bool,
    view_radius: i32,
    current_center: &mut ChunkPos,
    loaded_chunks: &mut HashSet<ChunkPos>,
) -> Result<()> {
    use sky_protocol::generated_packets::play::clientbound as s2c;
    if let Some((vitals, fall_dmg)) = state.world.record_player_movement(
        entity_id,
        player_pos,
        player_yaw,
        player_pitch,
        on_ground,
    ) {
        conn.send_packet(
            s2c::SET_HEALTH,
            &encode_set_health(vitals.health, vitals.food, vitals.saturation),
        )
        .await?;
        if fall_dmg > 0.0 {
            crate::sounds::broadcast_player_hurt_sound(&state.world, entity_id);
            state
                .world
                .broadcast_all(s2c::HURT_ANIMATION, encode_hurt_animation(entity_id, 0.0));
            if vitals.is_dead() {
                state.world.broadcast_all(
                    s2c::SYSTEM_CHAT,
                    encode_system_chat(&format!("{username} hit the ground too hard"), false),
                );
            }
        }
    }
    if let Some((below_state, step_pos)) = state.world.take_step_sound_block(entity_id) {
        crate::sounds::broadcast_player_step_sound(&state.world, below_state, step_pos);
    }
    state.world.broadcast_others(
        entity_id,
        s2c::TELEPORT_ENTITY,
        encode_teleport_entity(entity_id, player_pos, player_yaw, player_pitch, on_ground),
    );
    let new_center = ChunkPos {
        x: (player_pos[0].floor() as i32).div_euclid(16),
        z: (player_pos[2].floor() as i32).div_euclid(16),
    };
    if new_center != *current_center {
        *current_center = new_center;
        stream_missing_chunks(
            conn,
            *current_center,
            view_radius,
            loaded_chunks,
            &state.world,
        )
        .await?;
    }
    Ok(())
}

#[allow(clippy::too_many_arguments)]
async fn apply_bucket_interaction(
    conn: &mut FramedConnection,
    state: &SharedServerState,
    entity_id: i32,
    username: &str,
    uuid: Uuid,
    game_mode: GameMode,
    held_slot: usize,
    held_stack: ItemStack,
    clicked_pos: (i32, i32, i32),
    adj_pos: (i32, i32, i32),
    sneaking: bool,
) -> Result<()> {
    use sky_protocol::generated_packets::play::clientbound as s2c;
    let Some(held_key) = held_stack.key() else {
        return Ok(());
    };
    let Some((replacement_key, edits)) = sky_world::fluids::resolve_bucket_interaction(
        held_key,
        clicked_pos,
        adj_pos,
        sneaking,
        &|qx, qy, qz| state.world.get_block(qx, qy, qz),
    ) else {
        return Ok(());
    };

    let mut applied_any = false;
    let mut relight_chunks = HashSet::new();
    for (epos, est) in edits {
        let mut bev = BlockChangeEvent {
            player_username: username.to_owned(),
            player_uuid: uuid,
            pos: epos,
            kind: BlockChangeKind::Place,
            new_state_id: est,
            cancelled: false,
        };
        state.plugins.fire_block_change(&mut bev);
        if bev.cancelled {
            continue;
        }
        let prev = state.world.get_block(epos.0, epos.1, epos.2);
        if state.world.set_block(epos.0, epos.1, epos.2, est) {
            if !applied_any {
                crate::sounds::broadcast_bucket_sound(&state.world, held_key, epos);
            }
            applied_any = true;
            state.world.broadcast_all(
                s2c::BLOCK_UPDATE,
                encode_block_update(epos.0, epos.1, epos.2, est),
            );
            state.world.schedule_fluid_and_neighbors(epos);
            if sky_world::lighting::block_emission(prev) > 0
                || sky_world::lighting::block_emission(est) > 0
            {
                relight_chunks.insert(ChunkPos {
                    x: epos.0.div_euclid(16),
                    z: epos.2.div_euclid(16),
                });
            }
        }
    }

    for cpos in relight_chunks {
        if let Some(cpkt) = state.world.reencode_chunk_packet(cpos) {
            state.world.broadcast_all(s2c::LEVEL_CHUNK_WITH_LIGHT, cpkt);
        }
    }

    if applied_any
        && game_mode == GameMode::Survival
        && let Some(new_item) = ItemStack::from_key(replacement_key, 1)
        && let Some(inv_after) = state.world.mutate_player(entity_id, |p| {
            if p.inventory.main[held_slot].count > 1 {
                p.inventory.main[held_slot].count -= 1;
                let rem = p.inventory.insert(new_item);
                let _ = rem;
            } else {
                p.inventory.main[held_slot] = new_item;
            }
            p.inventory.clone()
        })
    {
        sync_player_inventory(conn, &inv_after).await?;
    }
    Ok(())
}
