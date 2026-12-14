//! Bytecode-verified Minecraft 26.3 (protocol 777) Survival, Combat, Inventory, WorldClock Time,
//! Item Pickup, Respawn, Sound, and Command Auto-Completion packet codecs.

use crate::buf::{PacketReader, PacketWriter};
use crate::config_play::GameMode;
use crate::error::ProtocolResult;

pub const CLIENT_CMD_PERFORM_RESPAWN: i32 = 0;

/// Encodes `ClientboundSetHealthPacket` (`health: f32, food: VarInt, saturation: f32`).
pub fn encode_set_health(health: f32, food: i32, saturation: f32) -> Vec<u8> {
    let mut w = PacketWriter::with_capacity(14);
    w.write_f32(health);
    w.write_varint(food);
    w.write_f32(saturation);
    w.into_inner()
}

/// Encodes bytecode-verified MC `26.3` `ClientboundSetExperiencePacket` (`s2c::SET_EXPERIENCE = 0x69`):
/// wire order: `(experienceProgress: f32, experienceLevel: VarInt, totalExperience: VarInt)`.
pub fn encode_set_experience(progress: f32, level: i32, total_xp: i32) -> Vec<u8> {
    let mut w = PacketWriter::with_capacity(14);
    w.write_f32(progress.clamp(0.0, 1.0));
    w.write_varint(level.max(0));
    w.write_varint(total_xp.max(0));
    w.into_inner()
}

/// Encodes bytecode-verified MC `26.3` `ClientboundUpdateMobEffectPacket` (`s2c::UPDATE_MOB_EFFECT = 0x87`):
/// `(entityId: VarInt, effect: holderRegistry VarInt 0-based, amplifier: VarInt, durationTicks: VarInt, flags: u8)`.
pub fn encode_update_mob_effect(
    entity_id: i32,
    effect_id: u32,
    amplifier: u8,
    duration_ticks: i32,
) -> Vec<u8> {
    let mut w = PacketWriter::with_capacity(20);
    w.write_varint(entity_id);
    w.write_varint(effect_id as i32);
    w.write_varint(i32::from(amplifier));
    w.write_varint(duration_ticks.max(0));
    w.write_u8(0x06); // FLAG_VISIBLE (0x02) | FLAG_SHOW_ICON (0x04)
    w.into_inner()
}

/// Encodes bytecode-verified MC `26.3` `ClientboundRemoveMobEffectPacket` (`s2c::REMOVE_MOB_EFFECT = 0x4F`):
/// `(entityId: VarInt, effect: holderRegistry VarInt 0-based)`.
pub fn encode_remove_mob_effect(entity_id: i32, effect_id: u32) -> Vec<u8> {
    let mut w = PacketWriter::with_capacity(10);
    w.write_varint(entity_id);
    w.write_varint(effect_id as i32);
    w.into_inner()
}

/// Encodes `ClientboundHurtAnimationPacket` (`id: VarInt, yaw: f32`).
pub fn encode_hurt_animation(entity_id: i32, hurt_yaw_deg: f32) -> Vec<u8> {
    let mut w = PacketWriter::with_capacity(10);
    w.write_varint(entity_id);
    w.write_f32(hurt_yaw_deg);
    w.into_inner()
}

/// Encodes `ClientboundAnimatePacket` (`id: VarInt, action: u8` -> `0 = SWING_MAIN_HAND`).
pub fn encode_animate(entity_id: i32, action: u8) -> Vec<u8> {
    let mut w = PacketWriter::with_capacity(8);
    w.write_varint(entity_id);
    w.write_u8(action);
    w.into_inner()
}

/// Encodes `ClientboundLevelEventPacket` (`s2c::LEVEL_EVENT = 0x2F`):
/// `(type: i32, pos: BlockPos, data: i32, globalEvent: bool)` — `type = 2001` spawns block-break particles + SFX!
pub fn encode_level_event(
    event_type: i32,
    pos: (i32, i32, i32),
    data: i32,
    global: bool,
) -> Vec<u8> {
    let mut w = PacketWriter::with_capacity(20);
    w.write_i32(event_type);
    w.write_block_pos(pos.0, pos.1, pos.2);
    w.write_i32(data);
    w.write_bool(global);
    w.into_inner()
}

/// Encodes `ClientboundBlockDestructionPacket` (`s2c::BLOCK_DESTRUCTION = 0x05`):
/// `(id: VarInt, pos: BlockPos, progress: u8)`.
pub fn encode_block_destruction(breaker_id: i32, pos: (i32, i32, i32), progress: u8) -> Vec<u8> {
    let mut w = PacketWriter::with_capacity(16);
    w.write_varint(breaker_id);
    w.write_block_pos(pos.0, pos.1, pos.2);
    w.write_u8(progress);
    w.into_inner()
}

/// Encodes MC `26.3` `ClientboundSetTimePacket` (`s2c::SET_TIME = 0x73`):
/// `(gameTime: i64, clockUpdates: Map<Holder<WorldClock>, ClockNetworkState>)`
/// where Overworld `WorldClock` holder ID is `0` (`holderRegistry`), followed by `(VarLong totalTicks, f32 partialTick, f32 rate)`.
pub fn encode_set_time_26_3(game_time: i64, day_time: i64, rate: f32) -> Vec<u8> {
    let mut w = PacketWriter::with_capacity(28);
    w.write_i64(game_time);
    w.write_varint(1); // 1 clock entry (minecraft:overworld)
    w.write_varint(0); // Registries.WORLD_CLOCK index 0 = minecraft:overworld
    w.write_varlong(day_time);
    w.write_f32(0.0); // partialTick
    w.write_f32(rate);
    w.into_inner()
}

/// Official MC `26.3` `Registries.DATA_COMPONENT_TYPE` protocol IDs (`registries.json`).
pub const DATA_COMPONENT_DAMAGE_ID: i32 = 3;
pub const DATA_COMPONENT_CUSTOM_NAME_ID: i32 = 6;
pub const DATA_COMPONENT_ENCHANTMENTS_ID: i32 = 13;
pub const DATA_COMPONENT_REPAIR_COST_ID: i32 = 19;
pub const DATA_COMPONENT_STORED_ENCHANTMENTS_ID: i32 = 45;
pub const DATA_COMPONENT_POTION_CONTENTS_ID: i32 = 53;

/// Full wire view of an `ItemStack` carrying MC `26.3` item data components.
#[derive(Debug, Clone, Copy, Default)]
pub struct WireItemStack<'a> {
    pub item_id: u32,
    pub count: u8,
    pub damage: u16,
    pub repair_cost: u8,
    pub potion_id: Option<u8>,
    pub enchantments: &'a [(u8, u8)],
    pub stored_enchantments: bool,
    pub custom_name: Option<&'a str>,
}

impl<'a> WireItemStack<'a> {
    pub const EMPTY: Self = Self {
        item_id: 0,
        count: 0,
        damage: 0,
        repair_cost: 0,
        potion_id: None,
        enchantments: &[],
        stored_enchantments: false,
        custom_name: None,
    };
}

/// Writes MC `26.3` `ItemStack.OPTIONAL_STREAM_CODEC` including `damage` (`3`), `custom_name` (`6`),
/// `enchantments` (`13`) / `stored_enchantments` (`45`), `repair_cost` (`19`), and `potion_contents` (`53`).
pub fn write_optional_item_stack_full(w: &mut PacketWriter, stack: WireItemStack<'_>) {
    if stack.item_id == 0 || stack.count == 0 {
        w.write_varint(0);
        return;
    }
    w.write_varint(i32::from(stack.count));
    w.write_varint(stack.item_id as i32);

    let has_damage = stack.damage > 0;
    let has_name = stack.custom_name.is_some_and(|s| !s.is_empty());
    let has_ench = !stack.enchantments.is_empty();
    let has_repair = stack.repair_cost > 0;
    let has_potion = stack.potion_id.is_some();
    let added = i32::from(has_damage)
        + i32::from(has_name)
        + i32::from(has_ench)
        + i32::from(has_repair)
        + i32::from(has_potion);

    w.write_varint(added);
    w.write_varint(0); // removed = 0

    if has_damage {
        w.write_varint(DATA_COMPONENT_DAMAGE_ID);
        w.write_varint(i32::from(stack.damage));
    }
    if let Some(name) = stack.custom_name
        && !name.is_empty()
    {
        w.write_varint(DATA_COMPONENT_CUSTOM_NAME_ID);
        w.write_u8(0x08); // TAG_String network NBT component
        w.write_u16(name.len().min(u16::MAX as usize) as u16);
        w.write_slice(&name.as_bytes()[..name.len().min(u16::MAX as usize)]);
    }
    if has_ench {
        let comp_id = if stack.stored_enchantments {
            DATA_COMPONENT_STORED_ENCHANTMENTS_ID
        } else {
            DATA_COMPONENT_ENCHANTMENTS_ID
        };
        w.write_varint(comp_id);
        w.write_varint(stack.enchantments.len() as i32);
        for &(eid, lvl) in stack.enchantments {
            w.write_varint(i32::from(eid));
            w.write_varint(i32::from(lvl));
        }
    }
    if has_repair {
        w.write_varint(DATA_COMPONENT_REPAIR_COST_ID);
        w.write_varint(i32::from(stack.repair_cost));
    }
    if let Some(pid) = stack.potion_id {
        w.write_varint(DATA_COMPONENT_POTION_CONTENTS_ID);
        w.write_bool(true); // Optional<Holder<Potion>> present
        w.write_varint(i32::from(pid));
        w.write_bool(false); // Optional<Integer> custom_color
        w.write_varint(0); // List<MobEffectInstance> custom_effects
        w.write_bool(false); // Optional<String> custom_name
    }
}

/// Encodes `ClientboundSetPlayerInventoryPacket` (`0x6E`) with full MC `26.3` item components.
pub fn encode_set_player_inventory_slot_full(slot: usize, stack: WireItemStack<'_>) -> Vec<u8> {
    let mut w = PacketWriter::with_capacity(32);
    w.write_varint(slot as i32);
    write_optional_item_stack_full(&mut w, stack);
    w.into_inner()
}

/// Encodes `ClientboundContainerSetContentPacket` (`0x12`) with full MC `26.3` item components.
pub fn encode_container_set_content_full(
    container_id: i32,
    state_id: i32,
    items: &[WireItemStack<'_>],
    carried: WireItemStack<'_>,
) -> Vec<u8> {
    let mut w = PacketWriter::with_capacity(16 + items.len() * 10);
    w.write_varint(container_id);
    w.write_varint(state_id);
    w.write_varint(items.len() as i32);
    for &st in items {
        write_optional_item_stack_full(&mut w, st);
    }
    write_optional_item_stack_full(&mut w, carried);
    w.into_inner()
}

/// Encodes `ClientboundContainerSetSlotPacket` (`0x14`) with full MC `26.3` item components.
pub fn encode_container_set_slot_full(
    container_id: i32,
    state_id: i32,
    slot: i16,
    item: WireItemStack<'_>,
) -> Vec<u8> {
    let mut w = PacketWriter::with_capacity(32);
    w.write_varint(container_id);
    w.write_varint(state_id);
    w.write_i16(slot);
    write_optional_item_stack_full(&mut w, item);
    w.into_inner()
}

/// Decodes bytecode-verified MC `26.3` `ServerboundContainerButtonClickPacket` (`c2s::CONTAINER_BUTTON_CLICK = 0x11`).
pub fn decode_container_button_click(r: &mut PacketReader<'_>) -> ProtocolResult<(i32, i32)> {
    let container_id = r.read_varint()?;
    let button_id = r.read_varint()?;
    Ok((container_id, button_id))
}

/// Decodes bytecode-verified MC `26.3` `ServerboundRenameItemPacket` (`c2s::RENAME_ITEM = 0x31`).
pub fn decode_rename_item(r: &mut PacketReader<'_>) -> ProtocolResult<String> {
    r.read_string(64)
}

/// Decodes bytecode-verified MC `26.3` `ServerboundInteractPacket` (`c2s::INTERACT = 0x1A`):
/// `(entityId: VarInt, hand: VarInt, location: LpVec3, usingSecondaryAction: bool)`.
pub fn decode_interact_entity(r: &mut PacketReader<'_>) -> ProtocolResult<(i32, i32, bool)> {
    let entity_id = r.read_varint()?;
    let hand = r.read_varint()?;
    // Skip LpVec3 (0x00 = ZERO, else 2 bytes + u32 + optional continuation VarInt if (b0 & 4) != 0)
    let b0 = r.read_u8()?;
    if b0 != 0 {
        let _b1 = r.read_u8()?;
        let _word = r.read_i32()?;
        if (b0 & 0x04) != 0 {
            let _extra = r.read_varint()?;
        }
    }
    let secondary_action = r.read_bool()?;
    Ok((entity_id, hand, secondary_action))
}

/// Encodes `ClientboundEntityEventPacket` (`s2c::ENTITY_EVENT = 0x22`: `entityId: i32, eventId: i8`).
/// Status `18` spawns animal love hearts!
pub fn encode_entity_event(entity_id: i32, status: i8) -> Vec<u8> {
    let mut w = PacketWriter::with_capacity(5);
    w.write_i32(entity_id);
    w.write_i8(status);
    w.into_inner()
}

/// Bitfield flags inside MC `26.3` `ServerboundPlayerInputPacket` (`c2s::PLAYER_INPUT = 0x2B`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct PlayerInputFlags {
    pub raw: u8,
}

impl PlayerInputFlags {
    pub const FORWARD: u8 = 0x01;
    pub const BACKWARD: u8 = 0x02;
    pub const LEFT: u8 = 0x04;
    pub const RIGHT: u8 = 0x08;
    pub const JUMP: u8 = 0x10;
    pub const SHIFT: u8 = 0x20;
    pub const SPRINT: u8 = 0x40;

    pub fn decode(r: &mut PacketReader<'_>) -> ProtocolResult<Self> {
        Ok(Self { raw: r.read_u8()? })
    }

    #[inline]
    pub const fn sneaking(self) -> bool {
        (self.raw & Self::SHIFT) != 0
    }

    #[inline]
    pub const fn sprinting(self) -> bool {
        (self.raw & Self::SPRINT) != 0
    }
}

/// Writes MC `26.3` `ItemStack.OPTIONAL_STREAM_CODEC` including `minecraft:damage` (`id = 3`) when `damage > 0`.
pub fn write_optional_item_stack(w: &mut PacketWriter, item_id: u32, count: u8, damage: u16) {
    if item_id == 0 || count == 0 {
        w.write_varint(0);
    } else {
        w.write_varint(i32::from(count));
        w.write_varint(item_id as i32);
        if damage > 0 {
            w.write_varint(1); // added = 1
            w.write_varint(0); // removed = 0
            w.write_varint(DATA_COMPONENT_DAMAGE_ID);
            w.write_varint(i32::from(damage));
        } else {
            w.write_varint(0);
            w.write_varint(0);
        }
    }
}

/// Encodes MC `26.3` `ClientboundSetPlayerInventoryPacket` (`s2c::SET_PLAYER_INVENTORY = 0x6E`):
/// `(slot: VarInt, contents: ItemStack.OPTIONAL_STREAM_CODEC)`.
pub fn encode_set_player_inventory_slot(slot: usize, item_id: u32, count: u8) -> Vec<u8> {
    encode_set_player_inventory_slot_damaged(slot, item_id, count, 0)
}

/// Encodes MC `26.3` `ClientboundSetPlayerInventoryPacket` including `minecraft:damage` (`id = 3`) when `damage > 0`.
pub fn encode_set_player_inventory_slot_damaged(
    slot: usize,
    item_id: u32,
    count: u8,
    damage: u16,
) -> Vec<u8> {
    let mut w = PacketWriter::with_capacity(20);
    w.write_varint(slot as i32);
    write_optional_item_stack(&mut w, item_id, count, damage);
    w.into_inner()
}

/// Encodes MC `26.3` `ClientboundOpenScreenPacket` (`s2c::OPEN_SCREEN = 0x3C`):
/// `(containerId: VarInt, menuType: VarInt, title: NetworkNbt String)`.
pub fn encode_open_screen(container_id: i32, menu_type: i32, title: &str) -> Vec<u8> {
    let mut w = PacketWriter::with_capacity(16 + title.len());
    w.write_varint(container_id);
    w.write_varint(menu_type);
    w.write_u8(0x08); // TAG_String (network NBT text component)
    w.write_u16(title.len() as u16);
    w.write_slice(title.as_bytes());
    w.into_inner()
}

/// Encodes MC `26.3` `ClientboundContainerSetContentPacket` (`s2c::CONTAINER_SET_CONTENT = 0x12`):
/// `(containerId: VarInt, stateId: VarInt, items: List<ItemStack>, carriedItem: ItemStack)`.
pub fn encode_container_set_content(
    container_id: i32,
    state_id: i32,
    items: &[(u32, u8, u16)],
    carried: (u32, u8, u16),
) -> Vec<u8> {
    let mut w = PacketWriter::with_capacity(16 + items.len() * 6);
    w.write_varint(container_id);
    w.write_varint(state_id);
    w.write_varint(items.len() as i32);
    for &(iid, cnt, dmg) in items {
        write_optional_item_stack(&mut w, iid, cnt, dmg);
    }
    write_optional_item_stack(&mut w, carried.0, carried.1, carried.2);
    w.into_inner()
}

/// Encodes MC `26.3` `ClientboundContainerSetSlotPacket` (`s2c::CONTAINER_SET_SLOT = 0x14`):
/// `(containerId: VarInt, stateId: VarInt, slot: i16, itemStack: ItemStack)`.
pub fn encode_container_set_slot(
    container_id: i32,
    state_id: i32,
    slot: i16,
    item: (u32, u8, u16),
) -> Vec<u8> {
    let mut w = PacketWriter::with_capacity(20);
    w.write_varint(container_id);
    w.write_varint(state_id);
    w.write_i16(slot);
    write_optional_item_stack(&mut w, item.0, item.1, item.2);
    w.into_inner()
}

/// Encodes MC `26.3` `ClientboundContainerSetDataPacket` (`s2c::CONTAINER_SET_DATA = 0x13`):
/// `(containerId: VarInt, id: i16, value: i16)`.
pub fn encode_container_set_data(container_id: i32, data_id: i16, value: i16) -> Vec<u8> {
    let mut w = PacketWriter::with_capacity(10);
    w.write_varint(container_id);
    w.write_i16(data_id);
    w.write_i16(value);
    w.into_inner()
}

/// Encodes MC `26.3` `ClientboundContainerClosePacket` (`s2c::CONTAINER_CLOSE = 0x11`).
pub fn encode_container_close(container_id: i32) -> Vec<u8> {
    let mut w = PacketWriter::with_capacity(5);
    w.write_varint(container_id);
    w.into_inner()
}

/// Decodes MC `26.3` `ServerboundContainerClosePacket` (`c2s::CONTAINER_CLOSE = 0x13`).
pub fn decode_container_close(r: &mut PacketReader<'_>) -> ProtocolResult<i32> {
    r.read_varint()
}

#[derive(Debug, Clone)]
pub struct HashedStackWire {
    pub item_id: u32,
    pub count: i32,
}

fn skip_hashed_stack(r: &mut PacketReader<'_>) -> ProtocolResult<Option<HashedStackWire>> {
    let present = r.read_bool()?;
    if !present {
        return Ok(None);
    }
    let item_id = r.read_varint()?.max(0) as u32;
    let count = r.read_varint()?;
    let added_len = r.read_usize_bounded(256)?;
    for _ in 0..added_len {
        let _comp_id = r.read_varint()?;
        let _hash = r.read_i32()?;
    }
    let removed_len = r.read_usize_bounded(256)?;
    for _ in 0..removed_len {
        let _comp_id = r.read_varint()?;
    }
    Ok(Some(HashedStackWire { item_id, count }))
}

#[derive(Debug, Clone)]
pub struct ContainerClickC2s {
    pub container_id: i32,
    pub state_id: i32,
    pub slot_num: i16,
    pub button_num: i8,
    pub mode: i32,
    pub changed_slots: Vec<(i16, Option<HashedStackWire>)>,
    pub carried_item: Option<HashedStackWire>,
}

/// Decodes bytecode-verified MC `26.3` `ServerboundContainerClickPacket` (`c2s::CONTAINER_CLICK = 0x12`).
pub fn decode_container_click(r: &mut PacketReader<'_>) -> ProtocolResult<ContainerClickC2s> {
    let container_id = r.read_varint()?;
    let state_id = r.read_varint()?;
    let slot_num = r.read_i16()?;
    let button_num = r.read_i8()?;
    let mode = r.read_varint()?;
    let changed_len = r.read_usize_bounded(128)?;
    let mut changed_slots = Vec::with_capacity(changed_len);
    for _ in 0..changed_len {
        let s = r.read_i16()?;
        let st = skip_hashed_stack(r)?;
        changed_slots.push((s, st));
    }
    let carried_item = skip_hashed_stack(r)?;
    Ok(ContainerClickC2s {
        container_id,
        state_id,
        slot_num,
        button_num,
        mode,
        changed_slots,
        carried_item,
    })
}

/// Encodes `ClientboundTakeItemEntityPacket` (`s2c::TAKE_ITEM_ENTITY = 0x7F`):
/// `(itemId: VarInt, playerId: VarInt, amount: VarInt)`.
pub fn encode_take_item_entity(
    item_entity_id: i32,
    collector_entity_id: i32,
    amount: u8,
) -> Vec<u8> {
    let mut w = PacketWriter::with_capacity(15);
    w.write_varint(item_entity_id);
    w.write_varint(collector_entity_id);
    w.write_varint(i32::from(amount));
    w.into_inner()
}

/// Decodes `ServerboundUseItemPacket` (`c2s::USE_ITEM = 0x43`): `(hand: VarInt, sequence: VarInt, yRot: f32, xRot: f32)`.
pub fn decode_use_item_rot(r: &mut PacketReader<'_>) -> ProtocolResult<(i32, i32, f32, f32)> {
    let hand = r.read_varint()?;
    let seq = r.read_varint()?;
    let y_rot = r.read_f32()?;
    let x_rot = r.read_f32()?;
    Ok((hand, seq, y_rot, x_rot))
}

pub fn decode_use_item(r: &mut PacketReader<'_>) -> ProtocolResult<(i32, i32)> {
    let (hand, seq, _, _) = decode_use_item_rot(r)?;
    Ok((hand, seq))
}

/// Decodes `ServerboundAttackPacket` (`entityId: VarInt` in MC 26.3).
pub fn decode_attack_entity(r: &mut PacketReader<'_>) -> ProtocolResult<i32> {
    r.read_varint()
}

/// Decodes `ServerboundClientCommandPacket` (`action: VarInt` -> `0 = PERFORM_RESPAWN`).
pub fn decode_client_command(r: &mut PacketReader<'_>) -> ProtocolResult<i32> {
    r.read_varint()
}

/// Encodes `ClientboundRespawnPacket` (`CommonPlayerSpawnInfo` + `u8 dataToKeep`).
pub fn encode_respawn(
    dimension_type_id: i32,
    dimension_name: &str,
    hashed_seed: i64,
    game_mode: GameMode,
    sea_level: i32,
    data_to_keep: u8,
) -> Vec<u8> {
    let mut w = PacketWriter::with_capacity(64);
    w.write_varint(dimension_type_id);
    w.write_string(dimension_name);
    w.write_i64(hashed_seed);
    w.write_u8(game_mode as u8);
    w.write_i8(-1); // previousGameType = none
    w.write_bool(false); // isDebug
    w.write_bool(false); // isFlat
    w.write_bool(false); // lastDeathLocation = empty
    w.write_varint(0); // portalCooldown
    w.write_varint(sea_level);
    w.write_u8(data_to_keep);
    w.into_inner()
}

/// Decodes `ServerboundCommandSuggestionPacket` (`id: VarInt, command: String`).
pub fn decode_command_suggestion(r: &mut PacketReader<'_>) -> ProtocolResult<(i32, String)> {
    let tx_id = r.read_varint()?;
    let command = r.read_string(32500)?;
    Ok((tx_id, command))
}

/// Encodes `ClientboundCommandSuggestionsPacket` (`id, start, length, List<Entry>`).
pub fn encode_command_suggestions(
    tx_id: i32,
    start: usize,
    length: usize,
    suggestions: &[String],
) -> Vec<u8> {
    let mut w = PacketWriter::with_capacity(16 + suggestions.len() * 16);
    w.write_varint(tx_id);
    w.write_varint(start as i32);
    w.write_varint(length as i32);
    w.write_varint(suggestions.len() as i32);
    for s in suggestions {
        w.write_string(s);
        w.write_bool(false); // Optional<Component> tooltip = empty
    }
    w.into_inner()
}

/// Vanilla `SoundSource` category ordinals in MC `26.3` (`777`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(i32)]
pub enum SoundSource {
    Master = 0,
    Music = 1,
    Records = 2,
    Weather = 3,
    Blocks = 4,
    Hostile = 5,
    Neutral = 6,
    Players = 7,
    Ambient = 8,
    Voice = 9,
    Ui = 10,
}

/// Encodes `ClientboundSoundPacket` (`0x77`: `Holder<SoundEvent>` registry ID + 1, source, fixed-point pos * 8, vol, pitch, seed).
pub fn encode_sound_effect(
    sound_registry_id: u32,
    source_category: i32,
    pos: [f64; 3],
    volume: f32,
    pitch: f32,
    seed: i64,
) -> Vec<u8> {
    let mut w = PacketWriter::with_capacity(36);
    w.write_varint((sound_registry_id + 1) as i32);
    w.write_varint(source_category);
    w.write_i32((pos[0] * 8.0) as i32);
    w.write_i32((pos[1] * 8.0) as i32);
    w.write_i32((pos[2] * 8.0) as i32);
    w.write_f32(volume);
    w.write_f32(pitch);
    w.write_i64(seed);
    w.into_inner()
}

/// Encodes `ClientboundSoundEntityPacket` (`0x76`: `Holder<SoundEvent>` registry ID + 1, source, entity ID, vol, pitch, seed).
pub fn encode_sound_entity(
    sound_registry_id: u32,
    source_category: i32,
    entity_id: i32,
    volume: f32,
    pitch: f32,
    seed: i64,
) -> Vec<u8> {
    let mut w = PacketWriter::with_capacity(32);
    w.write_varint((sound_registry_id + 1) as i32);
    w.write_varint(source_category);
    w.write_varint(entity_id);
    w.write_f32(volume);
    w.write_f32(pitch);
    w.write_i64(seed);
    w.into_inner()
}

/// Vanilla `RecipeBookType` enum order in MC `26.3` (`777`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RecipeBookType {
    Crafting = 0,
    Furnace = 1,
    BlastFurnace = 2,
    Smoker = 3,
}

impl RecipeBookType {
    pub fn from_varint(v: i32) -> Option<Self> {
        match v {
            0 => Some(Self::Crafting),
            1 => Some(Self::Furnace),
            2 => Some(Self::BlastFurnace),
            3 => Some(Self::Smoker),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct RecipeBookSettings {
    pub crafting_open: bool,
    pub crafting_filtering: bool,
    pub furnace_open: bool,
    pub furnace_filtering: bool,
    pub blast_furnace_open: bool,
    pub blast_furnace_filtering: bool,
    pub smoker_open: bool,
    pub smoker_filtering: bool,
}

/// Subset of MC `26.3` `Registries.SLOT_DISPLAY` IDs (`empty=0`, `any_fuel=1`, `item=4`, `tag=6`, `composite=10`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SlotDisplay {
    Empty,
    AnyFuel,
    Item(u32),
    Tag(String),
    Composite(Vec<SlotDisplay>),
}

impl SlotDisplay {
    pub fn write(&self, w: &mut PacketWriter) {
        match self {
            SlotDisplay::Empty => w.write_varint(0),
            SlotDisplay::AnyFuel => w.write_varint(1),
            SlotDisplay::Item(item_id) => {
                w.write_varint(4);
                w.write_varint(*item_id as i32);
            }
            SlotDisplay::Tag(tag) => {
                w.write_varint(6);
                w.write_string(tag);
            }
            SlotDisplay::Composite(items) => {
                w.write_varint(10);
                w.write_varint(items.len() as i32);
                for it in items {
                    it.write(w);
                }
            }
        }
    }
}

/// Subset of MC `26.3` `Registries.RECIPE_DISPLAY` (`crafting_shapeless=0`, `crafting_shaped=1`, `furnace=2`).
#[derive(Debug, Clone)]
pub enum RecipeDisplay {
    CraftingShapeless {
        ingredients: Vec<SlotDisplay>,
        result: SlotDisplay,
        crafting_station: SlotDisplay,
    },
    CraftingShaped {
        width: u8,
        height: u8,
        ingredients: Vec<SlotDisplay>,
        result: SlotDisplay,
        crafting_station: SlotDisplay,
    },
    Furnace {
        ingredient: SlotDisplay,
        fuel: SlotDisplay,
        result: SlotDisplay,
        crafting_station: SlotDisplay,
        duration: i32,
        experience: f32,
    },
}

impl RecipeDisplay {
    pub fn write(&self, w: &mut PacketWriter) {
        match self {
            RecipeDisplay::CraftingShapeless {
                ingredients,
                result,
                crafting_station,
            } => {
                w.write_varint(0);
                w.write_varint(ingredients.len() as i32);
                for ing in ingredients {
                    ing.write(w);
                }
                result.write(w);
                crafting_station.write(w);
            }
            RecipeDisplay::CraftingShaped {
                width,
                height,
                ingredients,
                result,
                crafting_station,
            } => {
                w.write_varint(1);
                w.write_varint(*width as i32);
                w.write_varint(*height as i32);
                w.write_varint(ingredients.len() as i32);
                for ing in ingredients {
                    ing.write(w);
                }
                result.write(w);
                crafting_station.write(w);
            }
            RecipeDisplay::Furnace {
                ingredient,
                fuel,
                result,
                crafting_station,
                duration,
                experience,
            } => {
                w.write_varint(2);
                ingredient.write(w);
                fuel.write(w);
                result.write(w);
                crafting_station.write(w);
                w.write_varint(*duration);
                w.write_f32(*experience);
            }
        }
    }
}

#[derive(Debug, Clone)]
pub struct RecipeBookAddEntry {
    pub id: u32,
    pub display: RecipeDisplay,
    pub group: Option<u32>,
    pub category_id: u32,
    pub flags: u8,
}

/// Encodes `ClientboundRecipeBookSettingsPacket` (`0x4D` — 8 booleans).
pub fn encode_recipe_book_settings(settings: &RecipeBookSettings) -> Vec<u8> {
    let mut w = PacketWriter::with_capacity(8);
    w.write_bool(settings.crafting_open);
    w.write_bool(settings.crafting_filtering);
    w.write_bool(settings.furnace_open);
    w.write_bool(settings.furnace_filtering);
    w.write_bool(settings.blast_furnace_open);
    w.write_bool(settings.blast_furnace_filtering);
    w.write_bool(settings.smoker_open);
    w.write_bool(settings.smoker_filtering);
    w.into_inner()
}

/// Encodes `ClientboundRecipeBookAddPacket` (`0x4B`).
pub fn encode_recipe_book_add(entries: &[RecipeBookAddEntry], replace: bool) -> Vec<u8> {
    let mut w = PacketWriter::with_capacity(64 + entries.len() * 32);
    w.write_varint(entries.len() as i32);
    for entry in entries {
        w.write_varint(entry.id as i32);
        entry.display.write(&mut w);
        match entry.group {
            Some(g) => {
                w.write_bool(true);
                w.write_varint(g as i32);
            }
            None => w.write_bool(false),
        }
        w.write_varint(entry.category_id as i32);
        w.write_bool(false); // Optional<List<Ingredient>> crafting_requirements
        w.write_u8(entry.flags);
    }
    w.write_bool(replace);
    w.into_inner()
}

/// Encodes `ClientboundRecipeBookRemovePacket` (`0x4C`).
pub fn encode_recipe_book_remove(ids: &[u32]) -> Vec<u8> {
    let mut w = PacketWriter::with_capacity(8 + ids.len() * 4);
    w.write_varint(ids.len() as i32);
    for id in ids {
        w.write_varint(*id as i32);
    }
    w.into_inner()
}

/// Encodes `ClientboundPlaceGhostRecipePacket` (`0x40`).
pub fn encode_place_ghost_recipe(container_id: i32, display: &RecipeDisplay) -> Vec<u8> {
    let mut w = PacketWriter::with_capacity(64);
    w.write_varint(container_id);
    display.write(&mut w);
    w.into_inner()
}

/// Decodes `ServerboundPlaceRecipePacket` (`0x27`: `containerId: VarInt, recipeId: VarInt, useMaxItems: bool`).
pub fn decode_place_recipe(r: &mut PacketReader<'_>) -> ProtocolResult<(i32, u32, bool)> {
    let container_id = r.read_varint()?;
    let recipe_id = r.read_varint()?.max(0) as u32;
    let use_max = r.read_bool()?;
    Ok((container_id, recipe_id, use_max))
}

/// Decodes `ServerboundRecipeBookChangeSettingsPacket` (`0x2F`: `bookType: VarInt, isOpen: bool, isFiltering: bool`).
pub fn decode_recipe_book_change_settings(
    r: &mut PacketReader<'_>,
) -> ProtocolResult<(RecipeBookType, bool, bool)> {
    let raw_type = r.read_varint()?;
    let book_type = RecipeBookType::from_varint(raw_type).unwrap_or(RecipeBookType::Crafting);
    let is_open = r.read_bool()?;
    let is_filtering = r.read_bool()?;
    Ok((book_type, is_open, is_filtering))
}

/// Decodes `ServerboundRecipeBookSeenRecipePacket` (`0x30`: `recipeId: VarInt`).
pub fn decode_recipe_book_seen_recipe(r: &mut PacketReader<'_>) -> ProtocolResult<u32> {
    Ok(r.read_varint()?.max(0) as u32)
}

/// Encodes bytecode-verified MC `26.3` `ClientboundMountScreenOpenPacket` (`s2c::MOUNT_SCREEN_OPEN = 0x2A`):
/// `VarInt container_id, VarInt inventory_columns, i32 entity_id`.
pub fn encode_mount_screen_open(
    container_id: i32,
    inventory_columns: i32,
    entity_id: i32,
) -> Vec<u8> {
    let mut w = PacketWriter::with_capacity(14);
    w.write_varint(container_id);
    w.write_varint(inventory_columns);
    w.write_i32(entity_id);
    w.into_inner()
}

/// Encodes bytecode-verified MC `26.3` `ClientboundMoveVehiclePacket` (`s2c::MOVE_VEHICLE = 0x3A`):
/// `f64 x, f64 y, f64 z, f32 y_rot, f32 x_rot`.
pub fn encode_move_vehicle(pos: [f64; 3], y_rot: f32, x_rot: f32) -> Vec<u8> {
    let mut w = PacketWriter::with_capacity(32);
    w.write_f64(pos[0]);
    w.write_f64(pos[1]);
    w.write_f64(pos[2]);
    w.write_f32(y_rot);
    w.write_f32(x_rot);
    w.into_inner()
}

/// Decodes bytecode-verified MC `26.3` `ServerboundMoveVehiclePacket` (`c2s::MOVE_VEHICLE = 0x22`).
pub fn decode_move_vehicle(r: &mut PacketReader<'_>) -> ProtocolResult<([f64; 3], f32, f32, bool)> {
    let x = r.read_f64()?;
    let y = r.read_f64()?;
    let z = r.read_f64()?;
    let y_rot = r.read_f32()?;
    let x_rot = r.read_f32()?;
    let on_ground = r.read_bool()?;
    Ok(([x, y, z], y_rot, x_rot, on_ground))
}

/// Decodes bytecode-verified MC `26.3` `ServerboundPaddleBoatPacket` (`c2s::PADDLE_BOAT = 0x23`).
pub fn decode_paddle_boat(r: &mut PacketReader<'_>) -> ProtocolResult<(bool, bool)> {
    let left = r.read_bool()?;
    let right = r.read_bool()?;
    Ok((left, right))
}

/// Vanilla `ServerboundPlayerCommandPacket$Action` ordinals in MC `26.3`:
/// `3 = START_RIDING_JUMP`, `4 = STOP_RIDING_JUMP`, `5 = OPEN_INVENTORY`.
pub mod player_command_action {
    pub const STOP_SLEEPING: i32 = 0;
    pub const START_SPRINTING: i32 = 1;
    pub const STOP_SPRINTING: i32 = 2;
    pub const START_RIDING_JUMP: i32 = 3;
    pub const STOP_RIDING_JUMP: i32 = 4;
    pub const OPEN_INVENTORY: i32 = 5;
    pub const START_FALL_FLYING: i32 = 6;
}

/// Decodes bytecode-verified MC `26.3` `ServerboundPlayerCommandPacket` (`c2s::PLAYER_COMMAND = 0x2A`).
pub fn decode_player_command(r: &mut PacketReader<'_>) -> ProtocolResult<(i32, i32, i32)> {
    let entity_id = r.read_varint()?;
    let action = r.read_varint()?;
    let data = r.read_varint()?;
    Ok((entity_id, action, data))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn attack_time_inventory_and_command_suggestions_roundtrip() {
        let mut w = PacketWriter::new();
        w.write_varint(77);
        let mut r = PacketReader::new(w.as_slice());
        assert_eq!(decode_attack_entity(&mut r).expect("attack"), 77);

        let inv_pkt = encode_set_player_inventory_slot(3, 1050, 1);
        let mut ir = PacketReader::new(&inv_pkt);
        assert_eq!(ir.read_varint().unwrap(), 3);
        assert_eq!(ir.read_varint().unwrap(), 1);
        assert_eq!(ir.read_varint().unwrap(), 1050);

        let time_pkt = encode_set_time_26_3(1200, 6000, 1.0);
        let mut tr = PacketReader::new(&time_pkt);
        assert_eq!(tr.read_i64().unwrap(), 1200);
        assert_eq!(tr.read_varint().unwrap(), 1);
        assert_eq!(tr.read_varint().unwrap(), 0);
        assert_eq!(tr.read_varlong().unwrap(), 6000);

        let pkt = encode_command_suggestions(5, 1, 2, &["gamemode".into(), "give".into()]);
        let mut sr = PacketReader::new(&pkt);
        assert_eq!(sr.read_varint().unwrap(), 5);
        assert_eq!(sr.read_varint().unwrap(), 1);
        assert_eq!(sr.read_varint().unwrap(), 2);
        assert_eq!(sr.read_varint().unwrap(), 2);
        assert_eq!(sr.read_string(64).unwrap(), "gamemode");

        // Phase 11: damaged item component patch (minecraft:damage = 3) & PlayerInputFlags
        let dmg_pkt = encode_set_player_inventory_slot_damaged(0, 850, 1, 17);
        let mut dr = PacketReader::new(&dmg_pkt);
        assert_eq!(dr.read_varint().unwrap(), 0); // slot
        assert_eq!(dr.read_varint().unwrap(), 1); // count
        assert_eq!(dr.read_varint().unwrap(), 850); // item_id
        assert_eq!(dr.read_varint().unwrap(), 1); // added components
        assert_eq!(dr.read_varint().unwrap(), 0); // removed components
        assert_eq!(dr.read_varint().unwrap(), DATA_COMPONENT_DAMAGE_ID);
        assert_eq!(dr.read_varint().unwrap(), 17);

        let inp_bytes = [PlayerInputFlags::SHIFT | PlayerInputFlags::SPRINT];
        let mut inpr = PacketReader::new(&inp_bytes);
        let inp = PlayerInputFlags::decode(&mut inpr).unwrap();
        assert!(inp.sneaking());
        assert!(inp.sprinting());

        // Phase 12: OpenScreen, ContainerSetContent, ContainerSetData & ContainerClick
        let open = encode_open_screen(3, 12, "Crafting");
        let mut or = PacketReader::new(&open);
        assert_eq!(or.read_varint().unwrap(), 3);
        assert_eq!(or.read_varint().unwrap(), 12);
        assert_eq!(or.read_u8().unwrap(), 0x08);

        let content = encode_container_set_content(3, 7, &[(0, 0, 0), (105, 4, 0)], (0, 0, 0));
        let mut cr = PacketReader::new(&content);
        assert_eq!(cr.read_varint().unwrap(), 3);
        assert_eq!(cr.read_varint().unwrap(), 7);
        assert_eq!(cr.read_varint().unwrap(), 2);

        let data = encode_container_set_data(4, 2, 30);
        let mut dtr = PacketReader::new(&data);
        assert_eq!(dtr.read_varint().unwrap(), 4);
        assert_eq!(dtr.read_i16().unwrap(), 2);
        assert_eq!(dtr.read_i16().unwrap(), 30);

        let mut cw = PacketWriter::new();
        cw.write_varint(3); // container_id
        cw.write_varint(7); // state_id
        cw.write_i16(1); // slot_num
        cw.write_i8(0); // button
        cw.write_varint(0); // PICKUP
        cw.write_varint(0); // changed_slots = 0
        cw.write_bool(false); // carried = empty
        let mut ckr = PacketReader::new(cw.as_slice());
        let clk = decode_container_click(&mut ckr).unwrap();
        assert_eq!(clk.container_id, 3);
        assert_eq!(clk.state_id, 7);
        assert_eq!(clk.slot_num, 1);

        // Phase 13: Recipe Book codecs
        let rbs = encode_recipe_book_settings(&RecipeBookSettings {
            crafting_open: true,
            ..Default::default()
        });
        assert_eq!(rbs, vec![1, 0, 0, 0, 0, 0, 0, 0]);
        let rba = encode_recipe_book_add(
            &[RecipeBookAddEntry {
                id: 7,
                display: RecipeDisplay::CraftingShapeless {
                    ingredients: vec![SlotDisplay::Item(100)],
                    result: SlotDisplay::Item(200),
                    crafting_station: SlotDisplay::Item(300),
                },
                group: None,
                category_id: 3,
                flags: 0x03,
            }],
            true,
        );
        let mut rbar = PacketReader::new(&rba);
        assert_eq!(rbar.read_varint().unwrap(), 1);
        assert_eq!(rbar.read_varint().unwrap(), 7);
        assert_eq!(rbar.read_varint().unwrap(), 0); // crafting_shapeless

        // Phase 16: SoundEffect & SoundEntity packets
        let se = encode_sound_effect(
            42,
            SoundSource::Blocks as i32,
            [8.5, -59.0, 9.25],
            1.0,
            0.95,
            123456,
        );
        let mut ser = PacketReader::new(&se);
        assert_eq!(ser.read_varint().unwrap(), 43); // registry_id + 1
        assert_eq!(ser.read_varint().unwrap(), SoundSource::Blocks as i32);
        assert_eq!(ser.read_i32().unwrap(), 68);
        assert_eq!(ser.read_i32().unwrap(), -472);
        assert_eq!(ser.read_i32().unwrap(), 74);
        assert!((ser.read_f32().unwrap() - 1.0).abs() < 1e-6);
        assert!((ser.read_f32().unwrap() - 0.95).abs() < 1e-6);
        assert_eq!(ser.read_i64().unwrap(), 123456);

        let see = encode_sound_entity(99, SoundSource::Players as i32, 17, 0.8, 1.1, -999);
        let mut seer = PacketReader::new(&see);
        assert_eq!(seer.read_varint().unwrap(), 100);
        assert_eq!(seer.read_varint().unwrap(), SoundSource::Players as i32);
        assert_eq!(seer.read_varint().unwrap(), 17);
        assert!((seer.read_f32().unwrap() - 0.8).abs() < 1e-6);
        assert!((seer.read_f32().unwrap() - 1.1).abs() < 1e-6);
        assert_eq!(seer.read_i64().unwrap(), -999);

        // Phase 18: Rich item components, ContainerButtonClick, RenameItem & InteractEntity
        let full_pkt = encode_set_player_inventory_slot_full(
            0,
            WireItemStack {
                item_id: 850,
                count: 1,
                damage: 12,
                repair_cost: 3,
                potion_id: None,
                enchantments: &[(8, 4), (40, 3)],
                stored_enchantments: false,
                custom_name: Some("Star Pick"),
            },
        );
        let mut fr = PacketReader::new(&full_pkt);
        assert_eq!(fr.read_varint().unwrap(), 0); // slot
        assert_eq!(fr.read_varint().unwrap(), 1); // count
        assert_eq!(fr.read_varint().unwrap(), 850); // item_id
        assert_eq!(fr.read_varint().unwrap(), 4); // added
        assert_eq!(fr.read_varint().unwrap(), 0); // removed

        // Phase 19: PotionContents component encoding
        let pot_pkt = encode_set_player_inventory_slot_full(
            1,
            WireItemStack {
                item_id: 1271,
                count: 1,
                potion_id: Some(13), // minecraft:swiftness
                ..Default::default()
            },
        );
        let mut pr = PacketReader::new(&pot_pkt);
        assert_eq!(pr.read_varint().unwrap(), 1);
        assert_eq!(pr.read_varint().unwrap(), 1);
        assert_eq!(pr.read_varint().unwrap(), 1271);
        assert_eq!(pr.read_varint().unwrap(), 1); // added
        assert_eq!(pr.read_varint().unwrap(), 0); // removed
        assert_eq!(pr.read_varint().unwrap(), DATA_COMPONENT_POTION_CONTENTS_ID);
        assert!(pr.read_bool().unwrap());
        assert_eq!(pr.read_varint().unwrap(), 13);

        let mut bw = PacketWriter::new();
        bw.write_varint(5);
        bw.write_varint(2);
        let mut br = PacketReader::new(bw.as_slice());
        assert_eq!(decode_container_button_click(&mut br).unwrap(), (5, 2));

        let mut rw = PacketWriter::new();
        rw.write_string("Excalibur");
        let mut rr = PacketReader::new(rw.as_slice());
        assert_eq!(decode_rename_item(&mut rr).unwrap(), "Excalibur");

        let mut iw = PacketWriter::new();
        iw.write_varint(42);
        iw.write_varint(0);
        iw.write_u8(0); // LpVec3::ZERO
        iw.write_bool(false);
        let mut ir2 = PacketReader::new(iw.as_slice());
        assert_eq!(decode_interact_entity(&mut ir2).unwrap(), (42, 0, false));

        // Phase 20: MountScreenOpen, MoveVehicle, PaddleBoat & PlayerCommand
        let ms = encode_mount_screen_open(7, 5, 404);
        let mut msr = PacketReader::new(&ms);
        assert_eq!(msr.read_varint().unwrap(), 7);
        assert_eq!(msr.read_varint().unwrap(), 5);
        assert_eq!(msr.read_i32().unwrap(), 404);

        let mv = encode_move_vehicle([12.5, -58.0, -3.25], 45.0, 0.0);
        let mut mvw = PacketWriter::new();
        mvw.write_slice(&mv);
        mvw.write_bool(true);
        let mut mvr = PacketReader::new(mvw.as_slice());
        let (vp, vy, vp_rot, vog) = decode_move_vehicle(&mut mvr).unwrap();
        assert_eq!(vp, [12.5, -58.0, -3.25]);
        assert!((vy - 45.0).abs() < 1e-6);
        assert!(vp_rot.abs() < 1e-6);
        assert!(vog);
    }
}
