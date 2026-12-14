//! Multiplayer player list (`PlayerInfo`) and entity spawn/move/remove packets for MC 26.3 (777).

use crate::buf::{PacketReader, PacketWriter};
use crate::config_play::GameMode;
use crate::error::ProtocolResult;
use crate::packets::ProfileProperty;
use uuid::Uuid;

/// Official `minecraft:player` protocol ID in `registries.json` (`minecraft:entity_type`) for MC 26.3.
pub const ENTITY_TYPE_PLAYER: i32 = 159;

/// Action bitmask for `ClientboundPlayerInfoUpdatePacket` (`ADD_PLAYER | UPDATE_GAME_MODE | UPDATE_LISTED | UPDATE_LATENCY`).
const PLAYER_INFO_ADD_MASK: u8 = 0b0001_1101;

#[derive(Debug, Clone)]
pub struct PlayerInfoEntry {
    pub uuid: Uuid,
    pub username: String,
    pub properties: Vec<ProfileProperty>,
    pub game_mode: GameMode,
    pub latency_ms: i32,
}

#[inline]
pub fn deg_to_angle_byte(deg: f32) -> i8 {
    ((deg.rem_euclid(360.0) * 256.0 / 360.0).floor() as i32) as i8
}

/// Encodes `ClientboundPlayerInfoUpdatePacket` adding one or more players to the tab list & skin cache.
pub fn encode_player_info_add(entries: &[PlayerInfoEntry]) -> Vec<u8> {
    let mut w = PacketWriter::with_capacity(64 * entries.len());
    w.write_u8(PLAYER_INFO_ADD_MASK);
    w.write_varint(entries.len() as i32);
    for e in entries {
        w.write_uuid(e.uuid);
        // Bit 0: ADD_PLAYER
        w.write_string(&e.username);
        w.write_varint(e.properties.len() as i32);
        for p in &e.properties {
            w.write_string(&p.name);
            w.write_string(&p.value);
            match &p.signature {
                Some(sig) => {
                    w.write_bool(true);
                    w.write_string(sig);
                }
                None => w.write_bool(false),
            }
        }
        // Bit 2: UPDATE_GAME_MODE
        w.write_varint(e.game_mode as i32);
        // Bit 3: UPDATE_LISTED
        w.write_bool(true);
        // Bit 4: UPDATE_LATENCY
        w.write_varint(e.latency_ms);
    }
    w.into_inner()
}

/// Encodes `ClientboundPlayerInfoRemovePacket`.
pub fn encode_player_info_remove(uuids: &[Uuid]) -> Vec<u8> {
    let mut w = PacketWriter::with_capacity(4 + uuids.len() * 16);
    w.write_varint(uuids.len() as i32);
    for &u in uuids {
        w.write_uuid(u);
    }
    w.into_inner()
}

/// Encodes `ClientboundAddEntityPacket` (`minecraft:add_entity`) for any entity or mob (`entity_type`).
pub fn encode_add_entity(
    entity_id: i32,
    uuid: Uuid,
    entity_type: i32,
    pos: [f64; 3],
    yaw_deg: f32,
    pitch_deg: f32,
) -> Vec<u8> {
    let mut w = PacketWriter::with_capacity(64);
    w.write_varint(entity_id);
    w.write_uuid(uuid);
    w.write_varint(entity_type);
    w.write_f64(pos[0]);
    w.write_f64(pos[1]);
    w.write_f64(pos[2]);
    // Vec3.LP_STREAM_CODEC: zero velocity is encoded as single 0x00 byte in MC 26.3
    w.write_u8(0);
    w.write_i8(deg_to_angle_byte(pitch_deg));
    let yaw_b = deg_to_angle_byte(yaw_deg);
    w.write_i8(yaw_b);
    w.write_i8(yaw_b); // yHeadRot
    w.write_varint(0); // data
    w.into_inner()
}

/// Encodes `ClientboundAddEntityPacket` (`minecraft:add_entity`) for a visible remote player (`type = 159`).
pub fn encode_add_player_entity(
    entity_id: i32,
    uuid: Uuid,
    pos: [f64; 3],
    yaw_deg: f32,
    pitch_deg: f32,
) -> Vec<u8> {
    encode_add_entity(entity_id, uuid, ENTITY_TYPE_PLAYER, pos, yaw_deg, pitch_deg)
}

/// Decodes `(entity_id, uuid, entity_type, pos)` from `ClientboundAddEntityPacket`.
pub fn decode_add_entity(r: &mut PacketReader<'_>) -> ProtocolResult<(i32, Uuid, i32, [f64; 3])> {
    let id = r.read_varint()?;
    let uuid = r.read_uuid()?;
    let entity_type = r.read_varint()?;
    let x = r.read_f64()?;
    let y = r.read_f64()?;
    let z = r.read_f64()?;
    Ok((id, uuid, entity_type, [x, y, z]))
}

/// Encodes `ClientboundTeleportEntityPacket` (`minecraft:teleport_entity`) for smooth remote movement.
pub fn encode_teleport_entity(
    entity_id: i32,
    pos: [f64; 3],
    yaw_deg: f32,
    pitch_deg: f32,
    on_ground: bool,
) -> Vec<u8> {
    let mut w = PacketWriter::with_capacity(68);
    w.write_varint(entity_id);
    w.write_f64(pos[0]);
    w.write_f64(pos[1]);
    w.write_f64(pos[2]);
    w.write_f64(0.0);
    w.write_f64(0.0);
    w.write_f64(0.0);
    w.write_f32(yaw_deg);
    w.write_f32(pitch_deg);
    w.write_i32(0); // Relative.SET_STREAM_CODEC = all absolute
    w.write_bool(on_ground);
    w.into_inner()
}

/// Encodes `ClientboundRemoveEntitiesPacket` (`minecraft:remove_entities`).
pub fn encode_remove_entities(entity_ids: &[i32]) -> Vec<u8> {
    let mut w = PacketWriter::with_capacity(4 + entity_ids.len() * 5);
    w.write_varint(entity_ids.len() as i32);
    for &id in entity_ids {
        w.write_varint(id);
    }
    w.into_inner()
}

/// Bytecode-verified MC `26.3` `ClientboundSetEntityDataPacket` (`s2c::SET_ENTITY_DATA = 0x65`)
/// syncing `Entity.DATA_SHARED_FLAGS_ID` (`index 0`, `BYTE` serializer `0`: `0x01` on_fire, `0x02` sneak, `0x08` sprint),
/// `Entity.DATA_AIR_SUPPLY_ID` (`index 1`, `INT` serializer `1`: `0..=300`),
/// and `Entity.DATA_POSE` (`index 6`, `POSE` serializer `20`: `0 = STANDING`, `5 = CROUCHING`).
pub fn encode_entity_metadata_full(
    entity_id: i32,
    on_fire: bool,
    sneaking: bool,
    sprinting: bool,
    air_supply: i32,
) -> Vec<u8> {
    encode_entity_metadata_with_effects(
        entity_id, on_fire, sneaking, sprinting, false, false, air_supply,
    )
}

/// Extended `SET_ENTITY_DATA` (`0x65`) including `FLAG_INVISIBLE` (`0x20`) and `FLAG_GLOWING` (`0x40`).
pub fn encode_entity_metadata_with_effects(
    entity_id: i32,
    on_fire: bool,
    sneaking: bool,
    sprinting: bool,
    invisible: bool,
    glowing: bool,
    air_supply: i32,
) -> Vec<u8> {
    let mut w = PacketWriter::with_capacity(24);
    w.write_varint(entity_id);

    // Entry 0: DATA_SHARED_FLAGS_ID (index = 0, EntityDataSerializers.BYTE = 0)
    let mut shared_flags = 0u8;
    if on_fire {
        shared_flags |= 0x01; // FLAG_ON_FIRE (1 << 0)
    }
    if sneaking {
        shared_flags |= 0x02; // FLAG_SHIFT_KEY_DOWN (1 << 1)
    }
    if sprinting {
        shared_flags |= 0x08; // FLAG_SPRINTING (1 << 3)
    }
    if invisible {
        shared_flags |= 0x20; // FLAG_INVISIBLE (1 << 5)
    }
    if glowing {
        shared_flags |= 0x40; // FLAG_GLOWING (1 << 6)
    }
    w.write_u8(0);
    w.write_varint(0);
    w.write_u8(shared_flags);

    // Entry 1: DATA_AIR_SUPPLY_ID (index = 1, EntityDataSerializers.INT = 1)
    w.write_u8(1);
    w.write_varint(1);
    w.write_varint(air_supply);

    // Entry 6: DATA_POSE (index = 6, EntityDataSerializers.POSE = 20)
    w.write_u8(6);
    w.write_varint(20);
    w.write_varint(if sneaking { 5 } else { 0 }); // Pose.CROUCHING = 5, Pose.STANDING = 0

    // EOF_MARKER
    w.write_u8(0xFF);
    w.into_inner()
}

/// Encodes bytecode-verified MC `26.3` `SET_ENTITY_DATA` (`0x65`) for `AreaEffectCloud`:
/// - Index `8` (`DATA_RADIUS`, `FLOAT = 3`)
/// - Index `9` (`DATA_WAITING`, `BOOLEAN = 8`)
/// - Index `10` (`DATA_PARTICLE`, `PARTICLE = 9` -> `entity_effect = 28` + `i32 argb_color`)
pub fn encode_area_effect_cloud_metadata(
    entity_id: i32,
    radius: f32,
    waiting: bool,
    argb_color: i32,
) -> Vec<u8> {
    let mut w = PacketWriter::with_capacity(32);
    w.write_varint(entity_id);
    w.write_u8(8);
    w.write_varint(3);
    w.write_f32(radius.clamp(0.0, 32.0));
    w.write_u8(9);
    w.write_varint(8);
    w.write_bool(waiting);
    w.write_u8(10);
    w.write_varint(9);
    w.write_varint(28); // ParticleTypes.ENTITY_EFFECT = 28
    w.write_i32(argb_color);
    w.write_u8(0xFF);
    w.into_inner()
}

/// Encodes bytecode-verified MC `26.3` `SET_ENTITY_DATA` (`0x65`) for `Arrow`:
/// - Index `11` (`ID_EFFECT_COLOR`, `INT = 1`)
pub fn encode_tipped_arrow_metadata(entity_id: i32, argb_color: i32) -> Vec<u8> {
    let mut w = PacketWriter::with_capacity(12);
    w.write_varint(entity_id);
    w.write_u8(11);
    w.write_varint(1);
    w.write_varint(argb_color);
    w.write_u8(0xFF);
    w.into_inner()
}

/// Encodes `SET_ENTITY_DATA` (`0x65`) for `ThrowableItemProjectile` (`SplashPotion` / `LingeringPotion`):
/// - Index `8` (`DATA_ITEM_STACK`, `ITEM_STACK = 7`)
pub fn encode_thrown_potion_metadata(entity_id: i32, item_id: u32, potion_id: u8) -> Vec<u8> {
    let mut w = PacketWriter::with_capacity(24);
    w.write_varint(entity_id);
    w.write_u8(8);
    w.write_varint(7);
    crate::survival::write_optional_item_stack_full(
        &mut w,
        crate::survival::WireItemStack {
            item_id,
            count: 1,
            potion_id: Some(potion_id),
            ..Default::default()
        },
    );
    w.write_u8(0xFF);
    w.into_inner()
}

pub fn encode_entity_pose_and_flags(entity_id: i32, sneaking: bool, sprinting: bool) -> Vec<u8> {
    encode_entity_metadata_full(entity_id, false, sneaking, sprinting, 300)
}

/// Encodes bytecode-verified MC `26.3` `SET_ENTITY_DATA` (`0x65`) for `AgeableMob` / `Sheep`:
/// - Index `16` (`AgeableMob::DATA_BABY_ID`, serializer `8` = `BOOLEAN`)
/// - Optional index `18` (`Sheep::DATA_WOOL_ID`, serializer `0` = `BYTE`, bit `0x10` = sheared)
pub fn encode_entity_metadata_ageable(
    entity_id: i32,
    is_baby: bool,
    sheep_sheared: Option<bool>,
) -> Vec<u8> {
    let mut w = PacketWriter::with_capacity(16);
    w.write_varint(entity_id);
    // Entry 16: DATA_BABY_ID (BOOLEAN serializer = 8)
    w.write_u8(16);
    w.write_varint(8);
    w.write_bool(is_baby);
    if let Some(sheared) = sheep_sheared {
        // Entry 18: Sheep DATA_WOOL_ID (BYTE serializer = 0, bit 0x10 = sheared)
        w.write_u8(18);
        w.write_varint(0);
        w.write_u8(if sheared { 0x10 } else { 0x00 });
    }
    w.write_u8(0xFF);
    w.into_inner()
}

/// Encodes bytecode-verified MC `26.3` `SET_ENTITY_DATA` (`0x65`) for `ExperienceOrb`:
/// - Index `8` (`ExperienceOrb::DATA_VALUE`, serializer `1` = `INT` / `VarInt`)
pub fn encode_experience_orb_metadata(entity_id: i32, xp_value: i32) -> Vec<u8> {
    let mut w = PacketWriter::with_capacity(12);
    w.write_varint(entity_id);
    w.write_u8(8);
    w.write_varint(1);
    w.write_varint(xp_value.max(1));
    w.write_u8(0xFF);
    w.into_inner()
}

/// Encodes bytecode-verified MC `26.3` `ClientboundSetPassengersPacket` (`s2c::SET_PASSENGERS = 0x6D`):
/// `VarInt vehicle_entity_id, VarInt len, [VarInt passenger_entity_id]`.
pub fn encode_set_passengers(vehicle_entity_id: i32, passengers: &[i32]) -> Vec<u8> {
    let mut w = PacketWriter::with_capacity(10 + passengers.len() * 5);
    w.write_varint(vehicle_entity_id);
    w.write_varint(passengers.len() as i32);
    for &pid in passengers {
        w.write_varint(pid);
    }
    w.into_inner()
}

/// Encodes bytecode-verified MC `26.3` `ClientboundSetEntityLinkPacket` (`s2c::SET_ENTITY_LINK = 0x66`):
/// `i32 source_entity_id, i32 dest_holder_id` (`0` = detached leash).
pub fn encode_set_entity_link(source_entity_id: i32, holder_entity_id: i32) -> Vec<u8> {
    let mut w = PacketWriter::with_capacity(8);
    w.write_i32(source_entity_id);
    w.write_i32(holder_entity_id);
    w.into_inner()
}

/// Encodes bytecode-verified MC `26.3` `ClientboundSetEquipmentPacket` (`s2c::SET_EQUIPMENT = 0x68`):
/// `slot_id`: `0=Mainhand, 1=Offhand, 2=Feet, 3=Legs, 4=Chest, 5=Head, 6=Body (Horse Armor), 7=Saddle`.
pub fn encode_set_equipment(
    entity_id: i32,
    slots: &[(u8, crate::survival::WireItemStack<'_>)],
) -> Vec<u8> {
    if slots.is_empty() {
        return Vec::new();
    }
    let mut w = PacketWriter::with_capacity(16 + slots.len() * 16);
    w.write_varint(entity_id);
    let last = slots.len() - 1;
    for (idx, &(slot_id, item)) in slots.iter().enumerate() {
        let b = (slot_id & 0x7F) | if idx < last { 0x80 } else { 0x00 };
        w.write_u8(b);
        crate::survival::write_optional_item_stack_full(&mut w, item);
    }
    w.into_inner()
}

/// Encodes bytecode-verified MC `26.3` `SET_ENTITY_DATA` (`0x65`) for `AbstractBoat`:
/// - Index `11` (`DATA_ID_PADDLE_LEFT`, `BOOLEAN = 8`)
/// - Index `12` (`DATA_ID_PADDLE_RIGHT`, `BOOLEAN = 8`)
pub fn encode_boat_metadata(entity_id: i32, paddle_left: bool, paddle_right: bool) -> Vec<u8> {
    let mut w = PacketWriter::with_capacity(16);
    w.write_varint(entity_id);
    w.write_u8(11);
    w.write_varint(8);
    w.write_bool(paddle_left);
    w.write_u8(12);
    w.write_varint(8);
    w.write_bool(paddle_right);
    w.write_u8(0xFF);
    w.into_inner()
}

/// Encodes bytecode-verified MC `26.3` `SET_ENTITY_DATA` (`0x65`) for `FishingHook`:
/// - Index `8` (`DATA_HOOKED_ENTITY`, `INT = 1`, encodes `hooked_eid + 1` or `0`)
/// - Index `9` (`DATA_BITING`, `BOOLEAN = 8`)
pub fn encode_fishing_hook_metadata(
    entity_id: i32,
    hooked_entity_id: Option<i32>,
    biting: bool,
) -> Vec<u8> {
    let mut w = PacketWriter::with_capacity(16);
    w.write_varint(entity_id);
    w.write_u8(8);
    w.write_varint(1);
    w.write_varint(hooked_entity_id.map_or(0, |id| id + 1));
    w.write_u8(9);
    w.write_varint(8);
    w.write_bool(biting);
    w.write_u8(0xFF);
    w.into_inner()
}

/// Encodes bytecode-verified MC `26.3` `SET_ENTITY_DATA` (`0x65`) for `AbstractHorse` / `Horse` / `AbstractChestedHorse`:
/// - Index `16` (`DATA_BABY_ID`, `BOOLEAN = 8`)
/// - Index `18` (`AbstractHorse::DATA_ID_FLAGS`, `BYTE = 0`, `0x02` = `FLAG_TAME`)
/// - Index `19`: `INT = 1` (`Horse::DATA_ID_TYPE_VARIANT`) OR `BOOLEAN = 8` (`AbstractChestedHorse::DATA_ID_CHEST`)
pub fn encode_horse_metadata(
    entity_id: i32,
    is_baby: bool,
    tamed: bool,
    horse_variant: Option<i32>,
    has_chest: Option<bool>,
) -> Vec<u8> {
    let mut w = PacketWriter::with_capacity(24);
    w.write_varint(entity_id);
    w.write_u8(16);
    w.write_varint(8);
    w.write_bool(is_baby);
    w.write_u8(18);
    w.write_varint(0);
    w.write_u8(if tamed { 0x02 } else { 0x00 });
    if let Some(variant) = horse_variant {
        w.write_u8(19);
        w.write_varint(1);
        w.write_varint(variant);
    } else if let Some(chest) = has_chest {
        w.write_u8(19);
        w.write_varint(8);
        w.write_bool(chest);
    }
    w.write_u8(0xFF);
    w.into_inner()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn add_player_entity_roundtrips_header() {
        let uid = Uuid::new_v4();
        let bytes = encode_add_player_entity(42, uid, [8.0, -58.0, 8.0], 90.0, 0.0);
        let mut r = PacketReader::new(&bytes);
        let (id, parsed_uid, etype, pos) = decode_add_entity(&mut r).expect("decode");
        assert_eq!(id, 42);
        assert_eq!(parsed_uid, uid);
        assert_eq!(etype, ENTITY_TYPE_PLAYER);
        assert_eq!(pos, [8.0, -58.0, 8.0]);

        let meta = encode_entity_pose_and_flags(42, true, false);
        let mut mr = PacketReader::new(&meta);
        assert_eq!(mr.read_varint().unwrap(), 42);
        assert_eq!(mr.read_u8().unwrap(), 0); // DATA_SHARED_FLAGS_ID
        assert_eq!(mr.read_varint().unwrap(), 0); // BYTE serializer
        assert_eq!(mr.read_u8().unwrap(), 0x02); // FLAG_SHIFT_KEY_DOWN
        assert_eq!(mr.read_u8().unwrap(), 1); // DATA_AIR_SUPPLY_ID
        assert_eq!(mr.read_varint().unwrap(), 1); // INT serializer
        assert_eq!(mr.read_varint().unwrap(), 300);
        assert_eq!(mr.read_u8().unwrap(), 6); // DATA_POSE
        assert_eq!(mr.read_varint().unwrap(), 20); // POSE serializer
        assert_eq!(mr.read_varint().unwrap(), 5); // Pose.CROUCHING
        assert_eq!(mr.read_u8().unwrap(), 0xFF); // EOF_MARKER
    }

    #[test]
    fn player_info_add_preserves_textures_property() {
        let uid = Uuid::new_v4();
        let bytes = encode_player_info_add(&[PlayerInfoEntry {
            uuid: uid,
            username: "Alex".into(),
            properties: vec![ProfileProperty {
                name: "textures".into(),
                value: "eyJ0ZXh0dXJlcyI6e319".into(),
                signature: Some("sig123".into()),
            }],
            game_mode: GameMode::Survival,
            latency_ms: 15,
        }]);
        let mut r = PacketReader::new(&bytes);
        assert_eq!(r.read_u8().unwrap(), 0b0001_1101);
        assert_eq!(r.read_varint().unwrap(), 1);
        assert_eq!(r.read_uuid().unwrap(), uid);
        assert_eq!(r.read_string(16).unwrap(), "Alex");
        assert_eq!(r.read_varint().unwrap(), 1);
        assert_eq!(r.read_string(64).unwrap(), "textures");
        assert_eq!(r.read_string(32767).unwrap(), "eyJ0ZXh0dXJlcyI6e319");
        assert!(r.read_bool().unwrap());
        assert_eq!(r.read_string(1024).unwrap(), "sig123");
        assert_eq!(r.read_varint().unwrap(), GameMode::Survival as i32);
        assert!(r.read_bool().unwrap());
        assert_eq!(r.read_varint().unwrap(), 15);
    }

    #[test]
    fn phase20_vehicle_mount_leash_and_fishing_metadata_roundtrip() {
        let sp = encode_set_passengers(500, &[101, 102]);
        let mut pr = PacketReader::new(&sp);
        assert_eq!(pr.read_varint().unwrap(), 500);
        assert_eq!(pr.read_varint().unwrap(), 2);
        assert_eq!(pr.read_varint().unwrap(), 101);
        assert_eq!(pr.read_varint().unwrap(), 102);

        let sl = encode_set_entity_link(201, 101);
        let mut lr = PacketReader::new(&sl);
        assert_eq!(lr.read_i32().unwrap(), 201);
        assert_eq!(lr.read_i32().unwrap(), 101);

        let hm = encode_horse_metadata(301, false, true, Some(5), None);
        let mut hr = PacketReader::new(&hm);
        assert_eq!(hr.read_varint().unwrap(), 301);
        assert_eq!(hr.read_u8().unwrap(), 16);
        assert_eq!(hr.read_varint().unwrap(), 8);
        assert!(!hr.read_bool().unwrap());
        assert_eq!(hr.read_u8().unwrap(), 18);
        assert_eq!(hr.read_varint().unwrap(), 0);
        assert_eq!(hr.read_u8().unwrap(), 0x02);
        assert_eq!(hr.read_u8().unwrap(), 19);
        assert_eq!(hr.read_varint().unwrap(), 1);
        assert_eq!(hr.read_varint().unwrap(), 5);
        assert_eq!(hr.read_u8().unwrap(), 0xFF);
    }
}
