//! Clean-room Vanilla MC `26.3` block-state placement, multi-block pairing (2-block doors,
//! 2-block beds, paired double chests), double-slab merging, stair inner/outer corner solver,
//! fence/wall/pane neighbor connection updates, and waterlogging.

use crate::generated_blocks::{
    self, block_by_name, block_by_state_id, block_properties_schema, default_state, is_air_state,
    state_property, with_state_property,
};

pub type Coord3 = (i32, i32, i32);
pub type BlockEdit = (Coord3, u32);

/// Horizontal cardinal direction (`North = -Z`, `South = +Z`, `West = -X`, `East = +X`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HorizDir {
    North,
    South,
    West,
    East,
}

impl HorizDir {
    pub const ALL: [Self; 4] = [Self::North, Self::South, Self::West, Self::East];

    /// Converts player yaw degrees (`0° = South +Z`, `90° = West -X`, `180° = North -Z`, `-90° = East +X`)
    /// into the horizontal cardinal direction the player is facing.
    #[inline]
    pub fn from_yaw(yaw_deg: f32) -> Self {
        let q = (((yaw_deg / 90.0) + 0.5).floor() as i32).rem_euclid(4);
        match q {
            0 => Self::South,
            1 => Self::West,
            2 => Self::North,
            _ => Self::East,
        }
    }

    #[inline]
    pub const fn from_packet_face(direction: i32) -> Option<Self> {
        match direction {
            2 => Some(Self::North),
            3 => Some(Self::South),
            4 => Some(Self::West),
            5 => Some(Self::East),
            _ => None,
        }
    }

    #[inline]
    pub fn parse(raw: &str) -> Option<Self> {
        match raw {
            "north" => Some(Self::North),
            "south" => Some(Self::South),
            "west" => Some(Self::West),
            "east" => Some(Self::East),
            _ => None,
        }
    }

    #[inline]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::North => "north",
            Self::South => "south",
            Self::West => "west",
            Self::East => "east",
        }
    }

    #[inline]
    pub const fn opposite(self) -> Self {
        match self {
            Self::North => Self::South,
            Self::South => Self::North,
            Self::West => Self::East,
            Self::East => Self::West,
        }
    }

    /// Clockwise when viewed from above (`N -> E -> S -> W -> N`).
    #[inline]
    pub const fn rotate_cw(self) -> Self {
        match self {
            Self::North => Self::East,
            Self::East => Self::South,
            Self::South => Self::West,
            Self::West => Self::North,
        }
    }

    /// Counter-clockwise when viewed from above (`N -> W -> S -> E -> N`).
    #[inline]
    pub const fn rotate_ccw(self) -> Self {
        match self {
            Self::North => Self::West,
            Self::West => Self::South,
            Self::South => Self::East,
            Self::East => Self::North,
        }
    }

    #[inline]
    pub const fn is_z_axis(self) -> bool {
        matches!(self, Self::North | Self::South)
    }

    #[inline]
    pub const fn offset(self) -> (i32, i32, i32) {
        match self {
            Self::North => (0, 0, -1),
            Self::South => (0, 0, 1),
            Self::West => (-1, 0, 0),
            Self::East => (1, 0, 0),
        }
    }
}

#[inline]
pub const fn face_offset(direction: i32) -> (i32, i32, i32) {
    match direction {
        0 => (0, -1, 0),
        1 => (0, 1, 0),
        2 => (0, 0, -1),
        3 => (0, 0, 1),
        4 => (-1, 0, 0),
        5 => (1, 0, 0),
        _ => (0, 0, 0),
    }
}

#[inline]
pub fn bare_block_name(state_id: u32) -> &'static str {
    block_by_state_id(state_id)
        .map(|b| b.name.strip_prefix("minecraft:").unwrap_or(b.name))
        .unwrap_or("air")
}

/// Returns `true` if `state_id` is pure water (`level=0`) or carries `waterlogged=true`.
#[inline]
pub fn is_water_at(state_id: u32) -> bool {
    (bare_block_name(state_id) == "water" && state_property(state_id, "level") == Some("0"))
        || state_property(state_id, "waterlogged") == Some("true")
}

/// Returns `true` if `state_id` can be overwritten by placing a block into its cell.
#[inline]
pub fn is_replaceable_state(state_id: u32) -> bool {
    if is_air_state(state_id) {
        return true;
    }
    matches!(
        bare_block_name(state_id),
        "water"
            | "lava"
            | "short_grass"
            | "tall_grass"
            | "fern"
            | "large_fern"
            | "dead_bush"
            | "snow"
            | "vine"
            | "glow_lichen"
    )
}

#[inline]
pub fn is_door_name(bare: &str) -> bool {
    bare.ends_with("_door") && !bare.ends_with("_trapdoor")
}

#[inline]
pub fn is_trapdoor_name(bare: &str) -> bool {
    bare.ends_with("_trapdoor")
}

#[inline]
pub fn is_stairs_name(bare: &str) -> bool {
    bare.ends_with("_stairs")
}

#[inline]
pub fn is_slab_name(bare: &str) -> bool {
    bare.ends_with("_slab")
}

#[inline]
pub fn is_fence_name(bare: &str) -> bool {
    bare.ends_with("_fence")
}

#[inline]
pub fn is_fence_gate_name(bare: &str) -> bool {
    bare.ends_with("_fence_gate")
}

#[inline]
pub fn is_wall_name(bare: &str) -> bool {
    bare.ends_with("_wall")
}

#[inline]
pub fn is_pane_or_bars_name(bare: &str) -> bool {
    bare == "iron_bars" || bare == "glass_pane" || bare.ends_with("_stained_glass_pane")
}

#[inline]
pub fn is_bed_name(bare: &str) -> bool {
    bare.ends_with("_bed")
}

#[inline]
pub fn is_chest_name(bare: &str) -> bool {
    matches!(bare, "chest" | "trapped_chest")
}

#[inline]
pub fn is_rail_name(bare: &str) -> bool {
    matches!(
        bare,
        "rail" | "powered_rail" | "detector_rail" | "activator_rail"
    )
}

/// Returns `true` if `state_id` is passable for arrows / player movement (non-colliding or open).
pub fn is_passable_state(state_id: u32) -> bool {
    if is_air_state(state_id) || state_id == default_state::WATER {
        return true;
    }
    let bare = bare_block_name(state_id);
    if matches!(
        bare,
        "torch"
            | "wall_torch"
            | "soul_torch"
            | "soul_wall_torch"
            | "redstone_torch"
            | "redstone_wall_torch"
            | "ladder"
            | "short_grass"
            | "tall_grass"
            | "fern"
            | "large_fern"
            | "dead_bush"
            | "dandelion"
            | "poppy"
            | "vine"
            | "rail"
            | "powered_rail"
            | "detector_rail"
            | "activator_rail"
    ) {
        return true;
    }
    if (is_door_name(bare) || is_trapdoor_name(bare) || is_fence_gate_name(bare))
        && state_property(state_id, "open") == Some("true")
    {
        return true;
    }
    false
}

/// Returns `true` if `state_id` provides a sturdy full-block side for horizontal connections/attachments.
pub fn is_sturdy_horizontal_face(state_id: u32) -> bool {
    if is_air_state(state_id) {
        return false;
    }
    let bare = bare_block_name(state_id);
    if is_replaceable_state(state_id)
        || is_door_name(bare)
        || is_trapdoor_name(bare)
        || is_fence_name(bare)
        || is_fence_gate_name(bare)
        || is_wall_name(bare)
        || is_pane_or_bars_name(bare)
        || is_bed_name(bare)
        || is_chest_name(bare)
        || is_stairs_name(bare)
        || matches!(
            bare,
            "torch"
                | "wall_torch"
                | "soul_torch"
                | "soul_wall_torch"
                | "redstone_torch"
                | "redstone_wall_torch"
                | "lantern"
                | "soul_lantern"
                | "ladder"
                | "dandelion"
                | "poppy"
                | "cactus"
                | "oak_leaves"
                | "spruce_leaves"
                | "birch_leaves"
                | "jungle_leaves"
                | "acacia_leaves"
                | "dark_oak_leaves"
                | "cherry_leaves"
        )
    {
        return false;
    }
    if is_slab_name(bare) {
        return state_property(state_id, "type") == Some("double");
    }
    true
}

/// Returns `true` if the top surface of `state_id` can support a standing torch, lantern, door, or bed.
pub fn is_sturdy_top_support(state_id: u32, allow_center_post: bool) -> bool {
    if is_sturdy_horizontal_face(state_id) {
        return true;
    }
    let bare = bare_block_name(state_id);
    if is_slab_name(bare) && matches!(state_property(state_id, "type"), Some("top" | "double")) {
        return true;
    }
    if is_stairs_name(bare) && state_property(state_id, "half") == Some("top") {
        return true;
    }
    if bare == "glass" || bare.ends_with("_stained_glass") {
        return true;
    }
    if allow_center_post && (is_fence_name(bare) || is_wall_name(bare)) {
        return true;
    }
    false
}

/// Returns `true` if the underside of `state_id` can support a hanging lantern.
pub fn is_hanging_bottom_support(state_id: u32) -> bool {
    if is_sturdy_horizontal_face(state_id) {
        return true;
    }
    let bare = bare_block_name(state_id);
    if is_slab_name(bare) && matches!(state_property(state_id, "type"), Some("bottom" | "double")) {
        return true;
    }
    if is_stairs_name(bare) && state_property(state_id, "half") == Some("bottom") {
        return true;
    }
    is_fence_name(bare) || is_wall_name(bare) || bare == "iron_bars" || bare == "chain"
}

fn set_if_present(state_id: u32, prop: &str, value: &str) -> u32 {
    with_state_property(state_id, prop, value).unwrap_or(state_id)
}

fn stair_facing_and_half(state_id: u32) -> Option<(HorizDir, &'static str)> {
    let bare = bare_block_name(state_id);
    if !is_stairs_name(bare) {
        return None;
    }
    let f = HorizDir::parse(state_property(state_id, "facing")?)?;
    let h = state_property(state_id, "half")?;
    Some((f, h))
}

fn can_take_stair_shape(
    pos: (i32, i32, i32),
    self_facing: HorizDir,
    self_half: &str,
    check_dir: HorizDir,
    get_block: &dyn Fn(i32, i32, i32) -> u32,
) -> bool {
    let (dx, dy, dz) = check_dir.offset();
    let other = get_block(pos.0 + dx, pos.1 + dy, pos.2 + dz);
    !matches!(stair_facing_and_half(other), Some((of, oh)) if of == self_facing && oh == self_half)
}

/// Computes Vanilla `StairBlock.getStairsShape` (`straight`, `inner_left`, `inner_right`, `outer_left`, `outer_right`).
pub fn compute_stair_shape(
    pos: (i32, i32, i32),
    facing: HorizDir,
    half: &str,
    get_block: &dyn Fn(i32, i32, i32) -> u32,
) -> &'static str {
    let (fdx, fdy, fdz) = facing.offset();
    let front = get_block(pos.0 + fdx, pos.1 + fdy, pos.2 + fdz);
    if let Some((front_facing, front_half)) = stair_facing_and_half(front)
        && front_half == half
        && front_facing.is_z_axis() != facing.is_z_axis()
        && can_take_stair_shape(pos, facing, half, front_facing.opposite(), get_block)
    {
        return if front_facing == facing.rotate_ccw() {
            "outer_left"
        } else {
            "outer_right"
        };
    }

    let (bdx, bdy, bdz) = facing.opposite().offset();
    let behind = get_block(pos.0 + bdx, pos.1 + bdy, pos.2 + bdz);
    if let Some((behind_facing, behind_half)) = stair_facing_and_half(behind)
        && behind_half == half
        && behind_facing.is_z_axis() != facing.is_z_axis()
        && can_take_stair_shape(pos, facing, half, behind_facing, get_block)
    {
        return if behind_facing == facing.rotate_ccw() {
            "inner_left"
        } else {
            "inner_right"
        };
    }

    "straight"
}

fn fence_connects_to(self_bare: &str, dir: HorizDir, neighbor_state: u32) -> bool {
    if is_sturdy_horizontal_face(neighbor_state) {
        return true;
    }
    let nb = bare_block_name(neighbor_state);
    if is_fence_name(nb) {
        let self_nether = self_bare == "nether_brick_fence";
        let nb_nether = nb == "nether_brick_fence";
        return self_nether == nb_nether;
    }
    if is_fence_gate_name(nb)
        && let Some(gf) = state_property(neighbor_state, "facing").and_then(HorizDir::parse)
    {
        return gf.is_z_axis() != dir.is_z_axis();
    }
    false
}

fn pane_connects_to(neighbor_state: u32) -> bool {
    if is_sturdy_horizontal_face(neighbor_state) {
        return true;
    }
    let nb = bare_block_name(neighbor_state);
    is_pane_or_bars_name(nb)
        || is_wall_name(nb)
        || nb == "glass"
        || nb.ends_with("_stained_glass")
        || nb == "tinted_glass"
}

fn wall_connects_to(dir: HorizDir, neighbor_state: u32) -> bool {
    if is_sturdy_horizontal_face(neighbor_state) {
        return true;
    }
    let nb = bare_block_name(neighbor_state);
    if is_wall_name(nb) || is_pane_or_bars_name(nb) {
        return true;
    }
    if is_fence_gate_name(nb)
        && let Some(gf) = state_property(neighbor_state, "facing").and_then(HorizDir::parse)
    {
        return gf.is_z_axis() != dir.is_z_axis();
    }
    false
}

/// Re-evaluates dynamic neighbor-dependent properties (`shape` on stairs, `north/south/east/west/up`
/// on fences, panes, and walls) for an existing block at `pos`.
pub fn recompute_connected_state(
    pos: (i32, i32, i32),
    current_state: u32,
    get_block: &dyn Fn(i32, i32, i32) -> u32,
) -> u32 {
    let bare = bare_block_name(current_state);
    if is_stairs_name(bare) {
        if let Some((facing, half)) = stair_facing_and_half(current_state) {
            let shape = compute_stair_shape(pos, facing, half, get_block);
            return set_if_present(current_state, "shape", shape);
        }
        return current_state;
    }

    if is_fence_name(bare) {
        let mut s = current_state;
        for dir in HorizDir::ALL {
            let (dx, dy, dz) = dir.offset();
            let nb = get_block(pos.0 + dx, pos.1 + dy, pos.2 + dz);
            let conn = if fence_connects_to(bare, dir, nb) {
                "true"
            } else {
                "false"
            };
            s = set_if_present(s, dir.as_str(), conn);
        }
        return s;
    }

    if is_pane_or_bars_name(bare) {
        let mut s = current_state;
        for dir in HorizDir::ALL {
            let (dx, dy, dz) = dir.offset();
            let nb = get_block(pos.0 + dx, pos.1 + dy, pos.2 + dz);
            let conn = if pane_connects_to(nb) {
                "true"
            } else {
                "false"
            };
            s = set_if_present(s, dir.as_str(), conn);
        }
        return s;
    }

    if is_wall_name(bare) {
        let above = get_block(pos.0, pos.1 + 1, pos.2);
        let above_solid = !is_air_state(above) && !is_replaceable_state(above);
        let mut arms = ["none"; 4];
        for (idx, dir) in HorizDir::ALL.into_iter().enumerate() {
            let (dx, dy, dz) = dir.offset();
            let nb = get_block(pos.0 + dx, pos.1 + dy, pos.2 + dz);
            if wall_connects_to(dir, nb) {
                let nb_above = get_block(pos.0 + dx, pos.1 + 1, pos.2 + dz);
                arms[idx] = if above_solid && wall_connects_to(dir, nb_above) {
                    "tall"
                } else {
                    "low"
                };
            }
        }
        let straight_ns =
            arms[0] != "none" && arms[1] != "none" && arms[2] == "none" && arms[3] == "none";
        let straight_we =
            arms[2] != "none" && arms[3] != "none" && arms[0] == "none" && arms[1] == "none";
        let up_post = if !above_solid && (straight_ns || straight_we) {
            "false"
        } else {
            "true"
        };
        let mut s = current_state;
        s = set_if_present(s, "north", arms[0]);
        s = set_if_present(s, "south", arms[1]);
        s = set_if_present(s, "west", arms[2]);
        s = set_if_present(s, "east", arms[3]);
        s = set_if_present(s, "up", up_post);
        return s;
    }

    if is_rail_name(bare) {
        let shape = compute_rail_shape(pos, bare, HorizDir::North, get_block);
        return set_if_present(current_state, "shape", shape);
    }

    current_state
}

fn rail_at(get_block: &dyn Fn(i32, i32, i32) -> u32, x: i32, y: i32, z: i32) -> bool {
    let st = get_block(x, y, z);
    if is_rail_name(bare_block_name(st)) {
        return true;
    }
    let st_up = get_block(x, y + 1, z);
    is_rail_name(bare_block_name(st_up)) || is_rail_name(bare_block_name(get_block(x, y - 1, z)))
}

fn compute_rail_shape(
    pos: Coord3,
    bare: &str,
    player_facing: HorizDir,
    get_block: &dyn Fn(i32, i32, i32) -> u32,
) -> &'static str {
    let (x, y, z) = pos;
    let n = rail_at(get_block, x, y, z - 1);
    let s = rail_at(get_block, x, y, z + 1);
    let w = rail_at(get_block, x - 1, y, z);
    let e = rail_at(get_block, x + 1, y, z);

    let up_n = is_rail_name(bare_block_name(get_block(x, y + 1, z - 1)));
    let up_s = is_rail_name(bare_block_name(get_block(x, y + 1, z + 1)));
    let up_w = is_rail_name(bare_block_name(get_block(x - 1, y + 1, z)));
    let up_e = is_rail_name(bare_block_name(get_block(x + 1, y + 1, z)));

    if up_e {
        return "ascending_east";
    }
    if up_w {
        return "ascending_west";
    }
    if up_n {
        return "ascending_north";
    }
    if up_s {
        return "ascending_south";
    }

    if bare == "rail" {
        if n && w && !s && !e {
            return "north_west";
        }
        if n && e && !s && !w {
            return "north_east";
        }
        if s && w && !n && !e {
            return "south_west";
        }
        if s && e && !n && !w {
            return "south_east";
        }
    }

    if (w || e) && !n && !s {
        "east_west"
    } else if (n || s) && !w && !e {
        "north_south"
    } else if matches!(player_facing, HorizDir::East | HorizDir::West) && !(n && s) {
        "east_west"
    } else {
        "north_south"
    }
}

/// Computes neighbor block updates around `changed_positions` when blocks are placed or broken.
pub fn compute_neighbor_updates(
    changed_positions: &[Coord3],
    get_block: &dyn Fn(i32, i32, i32) -> u32,
) -> Vec<BlockEdit> {
    const OFFSETS: [(i32, i32, i32); 6] = [
        (0, 0, -1),
        (0, 0, 1),
        (-1, 0, 0),
        (1, 0, 0),
        (0, -1, 0),
        (0, 1, 0),
    ];
    let mut visited: Vec<(i32, i32, i32)> = Vec::new();
    let mut updates: Vec<((i32, i32, i32), u32)> = Vec::new();

    for &(cx, cy, cz) in changed_positions {
        for (dx, dy, dz) in OFFSETS {
            let np = (cx + dx, cy + dy, cz + dz);
            if changed_positions.contains(&np) || visited.contains(&np) {
                continue;
            }
            visited.push(np);
            let old_st = get_block(np.0, np.1, np.2);
            if is_air_state(old_st) {
                continue;
            }
            let new_st = recompute_connected_state(np, old_st, get_block);
            if new_st != old_st {
                updates.push((np, new_st));
            }
        }
    }
    updates
}

/// Returns the paired chest position `(left_pos, right_pos)` if `state_id` at `pos` is half of a Double Chest.
/// Note: in Vanilla `generic_9x6`, the `right` chest's 27 slots occupy top rows `0..27` and `left` occupies `27..54`.
pub fn paired_chest_positions(
    pos: Coord3,
    state_id: u32,
    get_block: &dyn Fn(i32, i32, i32) -> u32,
) -> Option<(Coord3, Coord3)> {
    let bare = bare_block_name(state_id);
    if !is_chest_name(bare) {
        return None;
    }
    let ctype = state_property(state_id, "type")?;
    let facing = HorizDir::parse(state_property(state_id, "facing")?)?;
    match ctype {
        "left" => {
            let (dx, dy, dz) = facing.rotate_cw().offset();
            let other_pos = (pos.0 + dx, pos.1 + dy, pos.2 + dz);
            let other = get_block(other_pos.0, other_pos.1, other_pos.2);
            if bare_block_name(other) == bare
                && state_property(other, "facing") == Some(facing.as_str())
                && state_property(other, "type") == Some("right")
            {
                Some((other_pos, pos))
            } else {
                None
            }
        }
        "right" => {
            let (dx, dy, dz) = facing.rotate_ccw().offset();
            let other_pos = (pos.0 + dx, pos.1 + dy, pos.2 + dz);
            let other = get_block(other_pos.0, other_pos.1, other_pos.2);
            if bare_block_name(other) == bare
                && state_property(other, "facing") == Some(facing.as_str())
                && state_property(other, "type") == Some("left")
            {
                Some((pos, other_pos))
            } else {
                None
            }
        }
        _ => None,
    }
}

/// When a block `broken_state` at `pos` is broken, returns any coupled structural block edit:
/// - Other half of a 2-block Door (`AIR`)
/// - Other half of a 2-block Bed (`AIR`)
/// - Partner half of a Double Chest reverted back to `type=single`!
pub fn structural_break_followup(
    pos: Coord3,
    broken_state: u32,
    get_block: &dyn Fn(i32, i32, i32) -> u32,
) -> Option<BlockEdit> {
    let bare = bare_block_name(broken_state);
    if is_door_name(bare) {
        let half = state_property(broken_state, "half")?;
        let other_pos = if half == "lower" {
            (pos.0, pos.1 + 1, pos.2)
        } else {
            (pos.0, pos.1 - 1, pos.2)
        };
        let other = get_block(other_pos.0, other_pos.1, other_pos.2);
        if bare_block_name(other) == bare {
            return Some((other_pos, default_state::AIR));
        }
    } else if is_bed_name(bare) {
        let part = state_property(broken_state, "part")?;
        let facing = HorizDir::parse(state_property(broken_state, "facing")?)?;
        let dir = if part == "foot" {
            facing
        } else {
            facing.opposite()
        };
        let (dx, dy, dz) = dir.offset();
        let other_pos = (pos.0 + dx, pos.1 + dy, pos.2 + dz);
        let other = get_block(other_pos.0, other_pos.1, other_pos.2);
        if bare_block_name(other) == bare {
            return Some((other_pos, default_state::AIR));
        }
    } else if is_chest_name(bare)
        && let Some((a, b)) = paired_chest_positions(pos, broken_state, get_block)
    {
        let partner = if a == pos { b } else { a };
        let partner_state = get_block(partner.0, partner.1, partner.2);
        if let Some(single) = with_state_property(partner_state, "type", "single") {
            return Some((partner, single));
        }
    }
    None
}

/// Toggles interactive blocks (`*_door`, `*_trapdoor`, `*_fence_gate`) when right-clicked without sneaking.
pub fn toggle_interactive_block(
    pos: Coord3,
    clicked_state: u32,
    get_block: &dyn Fn(i32, i32, i32) -> u32,
) -> Option<Vec<BlockEdit>> {
    let bare = bare_block_name(clicked_state);
    if bare == "iron_door" || bare == "iron_trapdoor" {
        return None; // Iron doors/trapdoors require Redstone power (Stage 3)!
    }
    if !(is_door_name(bare) || is_trapdoor_name(bare) || is_fence_gate_name(bare)) {
        return None;
    }
    let cur_open = state_property(clicked_state, "open")?;
    let next_open = if cur_open == "true" { "false" } else { "true" };
    let toggled = with_state_property(clicked_state, "open", next_open)?;
    let mut edits = vec![(pos, toggled)];

    if is_door_name(bare)
        && let Some(half) = state_property(clicked_state, "half")
    {
        let partner_pos = if half == "lower" {
            (pos.0, pos.1 + 1, pos.2)
        } else {
            (pos.0, pos.1 - 1, pos.2)
        };
        let partner_st = get_block(partner_pos.0, partner_pos.1, partner_pos.2);
        if bare_block_name(partner_st) == bare
            && let Some(partner_toggled) = with_state_property(partner_st, "open", next_open)
        {
            edits.push((partner_pos, partner_toggled));
        }
    }
    Some(edits)
}

#[derive(Debug, Clone, Copy)]
pub struct PlacementRequest<'a> {
    pub item_key: &'a str,
    pub clicked_pos: (i32, i32, i32),
    pub face_direction: i32,
    pub cursor: [f32; 3],
    pub player_yaw_deg: f32,
    pub player_pitch_deg: f32,
    pub sneaking: bool,
}

/// Resolves exact Vanilla MC `26.3` block placement (`facing`, `half`, `shape`, `type`, `axis`,
/// `hinge`, `hanging`, `waterlogged`, 2-block doors/beds, double slabs, double chests, and neighbor connections).
///
/// Returns `Some(edits)` with all primary & neighbor `(BlockPos, state_id)` updates when valid.
pub fn resolve_block_placement(
    req: PlacementRequest<'_>,
    get_block: &dyn Fn(i32, i32, i32) -> u32,
) -> Option<Vec<BlockEdit>> {
    let bare_item = req
        .item_key
        .strip_prefix("minecraft:")
        .unwrap_or(req.item_key);
    let player_facing = HorizDir::from_yaw(req.player_yaw_deg);
    let (fdx, fdy, fdz) = face_offset(req.face_direction);
    let clicked_state = get_block(req.clicked_pos.0, req.clicked_pos.1, req.clicked_pos.2);
    let clicked_bare = bare_block_name(clicked_state);

    // 1. Slab double-merging on clicked inner face BEFORE advancing to adjacent cell!
    if is_slab_name(bare_item) && clicked_bare == bare_item {
        let cur_type = state_property(clicked_state, "type").unwrap_or("bottom");
        let merges_clicked = (cur_type == "bottom" && req.face_direction == 1)
            || (cur_type == "top" && req.face_direction == 0);
        if merges_clicked {
            let mut dbl = with_state_property(clicked_state, "type", "double")?;
            dbl = set_if_present(dbl, "waterlogged", "false");
            return Some(apply_with_neighbors(
                vec![(req.clicked_pos, dbl)],
                get_block,
            ));
        }
    }

    // If the clicked block itself is replaceable grass/fern/snow, replace in-place; else place on adjacent cell.
    let replace_clicked_in_place = matches!(
        clicked_bare,
        "short_grass" | "tall_grass" | "fern" | "large_fern" | "dead_bush" | "vine"
    );
    let target_pos = if replace_clicked_in_place {
        req.clicked_pos
    } else {
        (
            req.clicked_pos.0 + fdx,
            req.clicked_pos.1 + fdy,
            req.clicked_pos.2 + fdz,
        )
    };
    if !(-64..320).contains(&target_pos.1) {
        return None;
    }

    let existing_target = get_block(target_pos.0, target_pos.1, target_pos.2);
    let existing_bare = bare_block_name(existing_target);

    // Slab double-merging when target_pos already holds a matching single slab!
    if is_slab_name(bare_item) && existing_bare == bare_item {
        let cur_type = state_property(existing_target, "type").unwrap_or("bottom");
        if cur_type == "bottom" || cur_type == "top" {
            let mut dbl = with_state_property(existing_target, "type", "double")?;
            dbl = set_if_present(dbl, "waterlogged", "false");
            return Some(apply_with_neighbors(vec![(target_pos, dbl)], get_block));
        }
    }

    if !is_replaceable_state(existing_target) {
        return None;
    }
    let waterlogged_val = if is_water_at(existing_target) {
        "true"
    } else {
        "false"
    };

    // 2. Torches & Wall Torches (`torch`, `soul_torch`, `redstone_torch`)
    if let Some((standing_name, wall_name)) = match bare_item {
        "torch" => Some(("torch", "wall_torch")),
        "soul_torch" => Some(("soul_torch", "soul_wall_torch")),
        "redstone_torch" => Some(("redstone_torch", "redstone_wall_torch")),
        _ => None,
    } {
        if req.face_direction == 0 {
            return None;
        }
        if let Some(wall_dir) = HorizDir::from_packet_face(req.face_direction) {
            let (bdx, bdy, bdz) = wall_dir.opposite().offset();
            let support = get_block(target_pos.0 + bdx, target_pos.1 + bdy, target_pos.2 + bdz);
            if is_sturdy_horizontal_face(support) {
                let base = generated_blocks::default_state_by_name(wall_name)?;
                let st = with_state_property(base, "facing", wall_dir.as_str())?;
                return Some(apply_with_neighbors(vec![(target_pos, st)], get_block));
            }
        }
        let below = get_block(target_pos.0, target_pos.1 - 1, target_pos.2);
        if is_sturdy_top_support(below, true) {
            let st = generated_blocks::default_state_by_name(standing_name)?;
            return Some(apply_with_neighbors(vec![(target_pos, st)], get_block));
        }
        return None;
    }

    let block_range = block_by_name(bare_item)?;
    let mut state = block_range.default_state_id;
    state = set_if_present(state, "waterlogged", waterlogged_val);

    // 3. Lanterns (`lantern`, `soul_lantern`), Anvils & Grindstones
    if matches!(bare_item, "anvil" | "chipped_anvil" | "damaged_anvil") {
        state = set_if_present(state, "facing", player_facing.rotate_cw().as_str());
        return Some(apply_with_neighbors(vec![(target_pos, state)], get_block));
    }
    if bare_item == "grindstone" {
        let (face_str, facing_dir) = match req.face_direction {
            0 => ("ceiling", player_facing.opposite()),
            1 => ("floor", player_facing.opposite()),
            d => (
                "wall",
                HorizDir::from_packet_face(d).unwrap_or(player_facing.opposite()),
            ),
        };
        state = set_if_present(state, "face", face_str);
        state = set_if_present(state, "facing", facing_dir.as_str());
        return Some(apply_with_neighbors(vec![(target_pos, state)], get_block));
    }
    if matches!(bare_item, "lantern" | "soul_lantern") {
        let above = get_block(target_pos.0, target_pos.1 + 1, target_pos.2);
        let below = get_block(target_pos.0, target_pos.1 - 1, target_pos.2);
        let hanging = if req.face_direction == 0 {
            if is_hanging_bottom_support(above) {
                true
            } else if is_sturdy_top_support(below, true) {
                false
            } else {
                return None;
            }
        } else if is_sturdy_top_support(below, true) {
            false
        } else if is_hanging_bottom_support(above) {
            true
        } else {
            return None;
        };
        state = set_if_present(state, "hanging", if hanging { "true" } else { "false" });
        return Some(apply_with_neighbors(vec![(target_pos, state)], get_block));
    }

    // 4. 2-Block Doors (`*_door`)
    if is_door_name(bare_item) {
        let upper_pos = (target_pos.0, target_pos.1 + 1, target_pos.2);
        if upper_pos.1 >= 320
            || !is_replaceable_state(get_block(upper_pos.0, upper_pos.1, upper_pos.2))
        {
            return None;
        }
        let below = get_block(target_pos.0, target_pos.1 - 1, target_pos.2);
        if !is_sturdy_top_support(below, false) {
            return None;
        }
        let left_dir = player_facing.rotate_ccw();
        let right_dir = player_facing.rotate_cw();
        let left_nb = get_block(
            target_pos.0 + left_dir.offset().0,
            target_pos.1,
            target_pos.2 + left_dir.offset().2,
        );
        let right_nb = get_block(
            target_pos.0 + right_dir.offset().0,
            target_pos.1,
            target_pos.2 + right_dir.offset().2,
        );
        let hinge = if bare_block_name(left_nb) == bare_item {
            "right"
        } else if bare_block_name(right_nb) == bare_item {
            "left"
        } else {
            let lateral = match player_facing {
                HorizDir::North => req.cursor[0],
                HorizDir::South => 1.0 - req.cursor[0],
                HorizDir::West => 1.0 - req.cursor[2],
                HorizDir::East => req.cursor[2],
            };
            if lateral < 0.5 { "left" } else { "right" }
        };

        let mut base = state;
        base = set_if_present(base, "facing", player_facing.as_str());
        base = set_if_present(base, "hinge", hinge);
        base = set_if_present(base, "open", "false");
        base = set_if_present(base, "powered", "false");
        let lower = set_if_present(base, "half", "lower");
        let upper = set_if_present(base, "half", "upper");
        return Some(apply_with_neighbors(
            vec![(target_pos, lower), (upper_pos, upper)],
            get_block,
        ));
    }

    // 5. 2-Block Beds (`*_bed`)
    if is_bed_name(bare_item) {
        let (hdx, hdy, hdz) = player_facing.offset();
        let head_pos = (target_pos.0 + hdx, target_pos.1 + hdy, target_pos.2 + hdz);
        if !is_replaceable_state(get_block(head_pos.0, head_pos.1, head_pos.2)) {
            return None;
        }
        let mut base = state;
        base = set_if_present(base, "facing", player_facing.as_str());
        base = set_if_present(base, "occupied", "false");
        let foot = set_if_present(base, "part", "foot");
        let head = set_if_present(base, "part", "head");
        return Some(apply_with_neighbors(
            vec![(target_pos, foot), (head_pos, head)],
            get_block,
        ));
    }

    // 5b. Rails (`rail`, `powered_rail`, `detector_rail`, `activator_rail`)
    if is_rail_name(bare_item) {
        let below = get_block(target_pos.0, target_pos.1 - 1, target_pos.2);
        if !is_sturdy_top_support(below, false) {
            return None;
        }
        let shape = compute_rail_shape(target_pos, bare_item, player_facing, get_block);
        state = set_if_present(state, "shape", shape);
        state = set_if_present(state, "powered", "false");
        state = set_if_present(state, "waterlogged", "false");
        return Some(apply_with_neighbors(vec![(target_pos, state)], get_block));
    }

    // 6. Slabs (`*_slab`)
    if is_slab_name(bare_item) {
        let half_type =
            if req.face_direction == 0 || (req.face_direction != 1 && req.cursor[1] > 0.5) {
                "top"
            } else {
                "bottom"
            };
        state = set_if_present(state, "type", half_type);
        return Some(apply_with_neighbors(vec![(target_pos, state)], get_block));
    }

    // 7. Stairs (`*_stairs`)
    if is_stairs_name(bare_item) {
        let half = if req.face_direction == 0 || (req.face_direction != 1 && req.cursor[1] > 0.5) {
            "top"
        } else {
            "bottom"
        };
        state = set_if_present(state, "facing", player_facing.as_str());
        state = set_if_present(state, "half", half);
        let shape = compute_stair_shape(target_pos, player_facing, half, get_block);
        state = set_if_present(state, "shape", shape);
        return Some(apply_with_neighbors(vec![(target_pos, state)], get_block));
    }

    // 8. Trapdoors (`*_trapdoor`)
    if is_trapdoor_name(bare_item) {
        let (facing, half) = if let Some(hdir) = HorizDir::from_packet_face(req.face_direction) {
            let h = if req.cursor[1] > 0.5 { "top" } else { "bottom" };
            (hdir, h)
        } else {
            let h = if req.face_direction == 0 {
                "top"
            } else {
                "bottom"
            };
            (player_facing.opposite(), h)
        };
        state = set_if_present(state, "facing", facing.as_str());
        state = set_if_present(state, "half", half);
        state = set_if_present(state, "open", "false");
        state = set_if_present(state, "powered", "false");
        return Some(apply_with_neighbors(vec![(target_pos, state)], get_block));
    }

    // 9. Chests & Double Chests (`chest`, `trapped_chest`)
    if is_chest_name(bare_item) {
        let chest_facing = player_facing.opposite();
        state = set_if_present(state, "facing", chest_facing.as_str());
        state = set_if_present(state, "type", "single");

        if !req.sneaking {
            // Check clockwise neighbor -> new = left, neighbor = right
            let (cdx, cdy, cdz) = chest_facing.rotate_cw().offset();
            let cw_pos = (target_pos.0 + cdx, target_pos.1 + cdy, target_pos.2 + cdz);
            let cw_st = get_block(cw_pos.0, cw_pos.1, cw_pos.2);
            if bare_block_name(cw_st) == bare_item
                && state_property(cw_st, "facing") == Some(chest_facing.as_str())
                && state_property(cw_st, "type") == Some("single")
            {
                let left_st = set_if_present(state, "type", "left");
                let right_st = set_if_present(cw_st, "type", "right");
                return Some(apply_with_neighbors(
                    vec![(target_pos, left_st), (cw_pos, right_st)],
                    get_block,
                ));
            }
            // Check counter-clockwise neighbor -> new = right, neighbor = left
            let (ccdx, ccdy, ccdz) = chest_facing.rotate_ccw().offset();
            let ccw_pos = (
                target_pos.0 + ccdx,
                target_pos.1 + ccdy,
                target_pos.2 + ccdz,
            );
            let ccw_st = get_block(ccw_pos.0, ccw_pos.1, ccw_pos.2);
            if bare_block_name(ccw_st) == bare_item
                && state_property(ccw_st, "facing") == Some(chest_facing.as_str())
                && state_property(ccw_st, "type") == Some("single")
            {
                let right_st = set_if_present(state, "type", "right");
                let left_st = set_if_present(ccw_st, "type", "left");
                return Some(apply_with_neighbors(
                    vec![(target_pos, right_st), (ccw_pos, left_st)],
                    get_block,
                ));
            }
        }
        return Some(apply_with_neighbors(vec![(target_pos, state)], get_block));
    }

    // 10. Ladders (`ladder` — attaches to horizontal wall!)
    if bare_item == "ladder" {
        let dir = HorizDir::from_packet_face(req.face_direction)
            .unwrap_or_else(|| player_facing.opposite());
        let (bdx, bdy, bdz) = dir.opposite().offset();
        let wall_behind = get_block(target_pos.0 + bdx, target_pos.1 + bdy, target_pos.2 + bdz);
        if !is_sturdy_horizontal_face(wall_behind) {
            return None;
        }
        state = set_if_present(state, "facing", dir.as_str());
        return Some(apply_with_neighbors(vec![(target_pos, state)], get_block));
    }

    // 11. Fences, Panes/Bars, and Walls
    if is_fence_name(bare_item) || is_pane_or_bars_name(bare_item) || is_wall_name(bare_item) {
        state = recompute_connected_state(target_pos, state, get_block);
        return Some(apply_with_neighbors(vec![(target_pos, state)], get_block));
    }

    // 12. Generic schema-driven axis (`logs`, `pillars`, `chains`, `hay_block`, `deepslate`) & directional blocks!
    let schema = block_properties_schema(state);
    if schema
        .iter()
        .any(|p| p.name == "axis" && p.values.len() == 3)
    {
        let axis = match req.face_direction {
            2 | 3 => "z",
            4 | 5 => "x",
            _ => "y",
        };
        state = set_if_present(state, "axis", axis);
    } else if let Some(fspec) = schema.iter().find(|p| p.name == "facing") {
        if fspec.values.len() == 4 {
            let dir = if is_fence_gate_name(bare_item) {
                player_facing
            } else {
                player_facing.opposite()
            };
            state = set_if_present(state, "facing", dir.as_str());
        } else if fspec.values.len() == 6 {
            let six_dir = if matches!(bare_item, "end_rod" | "lightning_rod") {
                match req.face_direction {
                    0 => "down",
                    1 => "up",
                    2 => "north",
                    3 => "south",
                    4 => "west",
                    _ => "east",
                }
            } else if req.player_pitch_deg > 50.0 {
                "up"
            } else if req.player_pitch_deg < -50.0 {
                "down"
            } else {
                player_facing.opposite().as_str()
            };
            state = set_if_present(state, "facing", six_dir);
        }
    }

    Some(apply_with_neighbors(vec![(target_pos, state)], get_block))
}

fn apply_with_neighbors(
    mut primary: Vec<BlockEdit>,
    get_block: &dyn Fn(i32, i32, i32) -> u32,
) -> Vec<BlockEdit> {
    let overlay = |x: i32, y: i32, z: i32| -> u32 {
        for &(p, st) in &primary {
            if p == (x, y, z) {
                return st;
            }
        }
        get_block(x, y, z)
    };
    let changed_coords: Vec<(i32, i32, i32)> = primary.iter().map(|&(p, _)| p).collect();
    let nb = compute_neighbor_updates(&changed_coords, &overlay);
    primary.extend(nb);
    primary
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    fn mock_world_with_floor() -> HashMap<(i32, i32, i32), u32> {
        let mut m = HashMap::new();
        for z in -4..=4 {
            for x in -4..=4 {
                m.insert((x, 0, z), default_state::STONE);
            }
        }
        m
    }

    #[test]
    fn stairs_resolve_facing_half_and_inner_outer_corners() {
        let mut w = mock_world_with_floor();
        let get = |m: &HashMap<(i32, i32, i32), u32>| {
            let snap = m.clone();
            move |x, y, z| *snap.get(&(x, y, z)).unwrap_or(&default_state::AIR)
        };

        // Place first stair at (0, 1, 0) facing north, bottom half
        let edits1 = resolve_block_placement(
            PlacementRequest {
                item_key: "minecraft:oak_stairs",
                clicked_pos: (0, 0, 0),
                face_direction: 1,
                cursor: [0.5, 1.0, 0.5],
                player_yaw_deg: 180.0, // North
                player_pitch_deg: 20.0,
                sneaking: false,
            },
            &get(&w),
        )
        .expect("place stair 1");
        for (p, s) in edits1 {
            w.insert(p, s);
        }
        let s1 = w[&(0, 1, 0)];
        assert_eq!(state_property(s1, "facing"), Some("north"));
        assert_eq!(state_property(s1, "half"), Some("bottom"));
        assert_eq!(state_property(s1, "shape"), Some("straight"));

        // Place perpendicular stair in front at (0, 1, -1) facing east -> s1 neighbor updates to outer_right!
        let edits2 = resolve_block_placement(
            PlacementRequest {
                item_key: "minecraft:oak_stairs",
                clicked_pos: (0, 0, -1),
                face_direction: 1,
                cursor: [0.5, 1.0, 0.5],
                player_yaw_deg: -90.0, // East
                player_pitch_deg: 20.0,
                sneaking: false,
            },
            &get(&w),
        )
        .expect("place stair 2");
        for (p, s) in edits2 {
            w.insert(p, s);
        }
        assert_eq!(state_property(w[&(0, 1, 0)], "shape"), Some("outer_right"));

        // Top-half stair when clicking upper half of side face (cursor_y = 0.85)
        w.insert((2, 1, 0), default_state::STONE);
        let edits_top = resolve_block_placement(
            PlacementRequest {
                item_key: "minecraft:oak_stairs",
                clicked_pos: (2, 1, 0),
                face_direction: 4, // West (-X) -> places at (1, 1, 0)
                cursor: [0.0, 0.85, 0.5],
                player_yaw_deg: 0.0, // South
                player_pitch_deg: 0.0,
                sneaking: false,
            },
            &get(&w),
        )
        .expect("place top stair");
        assert_eq!(state_property(edits_top[0].1, "half"), Some("top"));
        assert_eq!(state_property(edits_top[0].1, "facing"), Some("south"));
    }

    #[test]
    fn slabs_place_bottom_top_waterlogged_and_merge_to_double() {
        let mut w = mock_world_with_floor();
        w.insert((3, 1, 3), default_state::WATER);
        let snap = w.clone();
        let edits_wl = resolve_block_placement(
            PlacementRequest {
                item_key: "minecraft:oak_slab",
                clicked_pos: (3, 0, 3),
                face_direction: 1,
                cursor: [0.5, 1.0, 0.5],
                player_yaw_deg: 0.0,
                player_pitch_deg: 0.0,
                sneaking: false,
            },
            &|x, y, z| *snap.get(&(x, y, z)).unwrap_or(&default_state::AIR),
        )
        .expect("waterlogged bottom slab");
        assert_eq!(state_property(edits_wl[0].1, "type"), Some("bottom"));
        assert_eq!(state_property(edits_wl[0].1, "waterlogged"), Some("true"));
        w.insert(edits_wl[0].0, edits_wl[0].1);

        // Clicking top face (face=1) of existing bottom slab merges it into type=double, waterlogged=false!
        let snap2 = w.clone();
        let edits_dbl = resolve_block_placement(
            PlacementRequest {
                item_key: "minecraft:oak_slab",
                clicked_pos: (3, 1, 3),
                face_direction: 1,
                cursor: [0.5, 0.5, 0.5],
                player_yaw_deg: 0.0,
                player_pitch_deg: 0.0,
                sneaking: false,
            },
            &|x, y, z| *snap2.get(&(x, y, z)).unwrap_or(&default_state::AIR),
        )
        .expect("merge double slab");
        assert_eq!(edits_dbl[0].0, (3, 1, 3));
        assert_eq!(state_property(edits_dbl[0].1, "type"), Some("double"));
        assert_eq!(state_property(edits_dbl[0].1, "waterlogged"), Some("false"));
    }

    #[test]
    fn fences_and_walls_connect_dynamically_and_straight_walls_drop_post() {
        let mut w = mock_world_with_floor();
        for x in -1..=1 {
            let snap = w.clone();
            let edits = resolve_block_placement(
                PlacementRequest {
                    item_key: "minecraft:cobblestone_wall",
                    clicked_pos: (x, 0, 0),
                    face_direction: 1,
                    cursor: [0.5, 1.0, 0.5],
                    player_yaw_deg: 0.0,
                    player_pitch_deg: 0.0,
                    sneaking: false,
                },
                &|qx, qy, qz| *snap.get(&(qx, qy, qz)).unwrap_or(&default_state::AIR),
            )
            .expect("place wall");
            for (p, s) in edits {
                w.insert(p, s);
            }
        }
        // Center wall at (0, 1, 0) connects west+east and drops center post (`up=false`)!
        let center = w[&(0, 1, 0)];
        assert_eq!(state_property(center, "west"), Some("low"));
        assert_eq!(state_property(center, "east"), Some("low"));
        assert_eq!(state_property(center, "up"), Some("false"));
    }

    #[test]
    fn doors_beds_wall_torches_lanterns_logs_and_double_chests_work() {
        let mut w = mock_world_with_floor();
        w.insert((0, 1, -2), default_state::STONE);
        w.insert((0, 3, 2), default_state::STONE);

        // Wall torch on South (+Z) face of (0, 1, -2) -> wall_torch[facing=south] at (0, 1, -1)
        let snap = w.clone();
        let wt = resolve_block_placement(
            PlacementRequest {
                item_key: "minecraft:torch",
                clicked_pos: (0, 1, -2),
                face_direction: 3, // South
                cursor: [0.5, 0.5, 1.0],
                player_yaw_deg: 180.0,
                player_pitch_deg: 0.0,
                sneaking: false,
            },
            &|x, y, z| *snap.get(&(x, y, z)).unwrap_or(&default_state::AIR),
        )
        .expect("wall torch");
        assert_eq!(bare_block_name(wt[0].1), "wall_torch");
        assert_eq!(state_property(wt[0].1, "facing"), Some("south"));

        // Hanging lantern under (0, 3, 2) -> lantern[hanging=true] at (0, 2, 2)
        let hl = resolve_block_placement(
            PlacementRequest {
                item_key: "minecraft:lantern",
                clicked_pos: (0, 3, 2),
                face_direction: 0, // Down
                cursor: [0.5, 0.0, 0.5],
                player_yaw_deg: 0.0,
                player_pitch_deg: 0.0,
                sneaking: false,
            },
            &|x, y, z| *snap.get(&(x, y, z)).unwrap_or(&default_state::AIR),
        )
        .expect("hanging lantern");
        assert_eq!(state_property(hl[0].1, "hanging"), Some("true"));

        // Horizontal X-axis oak_log
        let log_x = resolve_block_placement(
            PlacementRequest {
                item_key: "minecraft:oak_log",
                clicked_pos: (0, 1, -2),
                face_direction: 5, // East (+X) -> axis=x
                cursor: [1.0, 0.5, 0.5],
                player_yaw_deg: 0.0,
                player_pitch_deg: 0.0,
                sneaking: false,
            },
            &|x, y, z| *snap.get(&(x, y, z)).unwrap_or(&default_state::AIR),
        )
        .expect("oak log axis x");
        assert_eq!(state_property(log_x[0].1, "axis"), Some("x"));

        // 2-block Oak Door + toggle both halves!
        let door_edits = resolve_block_placement(
            PlacementRequest {
                item_key: "minecraft:oak_door",
                clicked_pos: (2, 0, 2),
                face_direction: 1,
                cursor: [0.2, 1.0, 0.5],
                player_yaw_deg: 180.0, // North
                player_pitch_deg: 0.0,
                sneaking: false,
            },
            &|x, y, z| *snap.get(&(x, y, z)).unwrap_or(&default_state::AIR),
        )
        .expect("2-block door");
        assert_eq!(door_edits.len(), 2);
        for (p, s) in door_edits {
            w.insert(p, s);
        }
        assert_eq!(state_property(w[&(2, 1, 2)], "half"), Some("lower"));
        assert_eq!(state_property(w[&(2, 2, 2)], "half"), Some("upper"));
        let dsnap = w.clone();
        let toggled = toggle_interactive_block((2, 1, 2), w[&(2, 1, 2)], &|x, y, z| {
            *dsnap.get(&(x, y, z)).unwrap_or(&default_state::AIR)
        })
        .expect("toggle 2-block door");
        assert_eq!(toggled.len(), 2);
        assert_eq!(state_property(toggled[0].1, "open"), Some("true"));
        assert_eq!(state_property(toggled[1].1, "open"), Some("true"));

        // Paired Double Chest
        for x in [0, 1] {
            let cs = w.clone();
            let ce = resolve_block_placement(
                PlacementRequest {
                    item_key: "minecraft:chest",
                    clicked_pos: (x, 0, 3),
                    face_direction: 1,
                    cursor: [0.5, 1.0, 0.5],
                    player_yaw_deg: 180.0, // Looking North -> chest faces South
                    player_pitch_deg: 0.0,
                    sneaking: false,
                },
                &|qx, qy, qz| *cs.get(&(qx, qy, qz)).unwrap_or(&default_state::AIR),
            )
            .expect("place chest");
            for (p, s) in ce {
                w.insert(p, s);
            }
        }
        let csnap = w.clone();
        let pair = paired_chest_positions((0, 1, 3), w[&(0, 1, 3)], &|qx, qy, qz| {
            *csnap.get(&(qx, qy, qz)).unwrap_or(&default_state::AIR)
        });
        assert!(
            pair.is_some(),
            "adjacent chests must pair into double chest"
        );
    }
}
