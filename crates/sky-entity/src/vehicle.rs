//! Rideable Boats (incl. Chest Boats) and Minecarts (regular, Chest, Furnace, TNT, Hopper)
//! with rail snapping, Powered/Detector/Activator rail interactions, and water buoyancy.

use sky_data::generated_entities::id as entity_id;
use sky_data::generated_items::id as item_id;
use uuid::Uuid;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VehicleKind {
    Boat(u32),      // Boat item ID (e.g. item_id::OAK_BOAT)
    ChestBoat(u32), // Chest Boat item ID
    Minecart,
    ChestMinecart,
    FurnaceMinecart,
    TntMinecart,
    HopperMinecart,
}

impl VehicleKind {
    pub const fn from_item_id(iid: u32) -> Option<Self> {
        match iid {
            item_id::OAK_BOAT
            | item_id::SPRUCE_BOAT
            | item_id::BIRCH_BOAT
            | item_id::JUNGLE_BOAT
            | item_id::ACACIA_BOAT
            | item_id::CHERRY_BOAT
            | item_id::DARK_OAK_BOAT
            | item_id::PALE_OAK_BOAT
            | item_id::MANGROVE_BOAT
            | item_id::POPLAR_BOAT => Some(Self::Boat(iid)),
            item_id::OAK_CHEST_BOAT
            | item_id::SPRUCE_CHEST_BOAT
            | item_id::BIRCH_CHEST_BOAT
            | item_id::JUNGLE_CHEST_BOAT
            | item_id::ACACIA_CHEST_BOAT
            | item_id::CHERRY_CHEST_BOAT
            | item_id::DARK_OAK_CHEST_BOAT
            | item_id::PALE_OAK_CHEST_BOAT
            | item_id::MANGROVE_CHEST_BOAT
            | item_id::POPLAR_CHEST_BOAT => Some(Self::ChestBoat(iid)),
            item_id::MINECART => Some(Self::Minecart),
            item_id::CHEST_MINECART => Some(Self::ChestMinecart),
            item_id::FURNACE_MINECART => Some(Self::FurnaceMinecart),
            item_id::TNT_MINECART => Some(Self::TntMinecart),
            item_id::HOPPER_MINECART => Some(Self::HopperMinecart),
            _ => None,
        }
    }

    pub const fn protocol_entity_type(self) -> i32 {
        match self {
            Self::Boat(iid) | Self::ChestBoat(iid) => match iid {
                item_id::SPRUCE_BOAT => entity_id::SPRUCE_BOAT as i32,
                item_id::SPRUCE_CHEST_BOAT => entity_id::SPRUCE_CHEST_BOAT as i32,
                item_id::BIRCH_BOAT => entity_id::BIRCH_BOAT as i32,
                item_id::BIRCH_CHEST_BOAT => entity_id::BIRCH_CHEST_BOAT as i32,
                item_id::JUNGLE_BOAT => entity_id::JUNGLE_BOAT as i32,
                item_id::JUNGLE_CHEST_BOAT => entity_id::JUNGLE_CHEST_BOAT as i32,
                item_id::ACACIA_BOAT => entity_id::ACACIA_BOAT as i32,
                item_id::ACACIA_CHEST_BOAT => entity_id::ACACIA_CHEST_BOAT as i32,
                item_id::CHERRY_BOAT => entity_id::CHERRY_BOAT as i32,
                item_id::CHERRY_CHEST_BOAT => entity_id::CHERRY_CHEST_BOAT as i32,
                item_id::DARK_OAK_BOAT => entity_id::DARK_OAK_BOAT as i32,
                item_id::DARK_OAK_CHEST_BOAT => entity_id::DARK_OAK_CHEST_BOAT as i32,
                item_id::PALE_OAK_BOAT => entity_id::PALE_OAK_BOAT as i32,
                item_id::PALE_OAK_CHEST_BOAT => entity_id::PALE_OAK_CHEST_BOAT as i32,
                item_id::MANGROVE_BOAT => entity_id::MANGROVE_BOAT as i32,
                item_id::MANGROVE_CHEST_BOAT => entity_id::MANGROVE_CHEST_BOAT as i32,
                item_id::POPLAR_BOAT => entity_id::POPLAR_BOAT as i32,
                item_id::POPLAR_CHEST_BOAT => entity_id::POPLAR_CHEST_BOAT as i32,
                item_id::OAK_CHEST_BOAT => entity_id::OAK_CHEST_BOAT as i32,
                _ => entity_id::OAK_BOAT as i32,
            },
            Self::Minecart => entity_id::MINECART as i32,
            Self::ChestMinecart => entity_id::CHEST_MINECART as i32,
            Self::FurnaceMinecart => entity_id::FURNACE_MINECART as i32,
            Self::TntMinecart => entity_id::TNT_MINECART as i32,
            Self::HopperMinecart => entity_id::HOPPER_MINECART as i32,
        }
    }

    pub const fn drop_item_id(self) -> u32 {
        match self {
            Self::Boat(iid) | Self::ChestBoat(iid) => iid,
            Self::Minecart => item_id::MINECART,
            Self::ChestMinecart => item_id::CHEST_MINECART,
            Self::FurnaceMinecart => item_id::FURNACE_MINECART,
            Self::TntMinecart => item_id::TNT_MINECART,
            Self::HopperMinecart => item_id::HOPPER_MINECART,
        }
    }

    pub const fn is_boat(self) -> bool {
        matches!(self, Self::Boat(_) | Self::ChestBoat(_))
    }

    pub const fn is_minecart(self) -> bool {
        !self.is_boat()
    }

    pub const fn max_passengers(self) -> usize {
        match self {
            Self::Boat(_) => 2,
            Self::ChestBoat(_)
            | Self::Minecart
            | Self::ChestMinecart
            | Self::FurnaceMinecart
            | Self::TntMinecart
            | Self::HopperMinecart => 1,
        }
    }
}

#[derive(Debug, Clone, Default)]
pub struct VehicleStepOutcome {
    pub moved: bool,
    pub eject_riders: bool,
    pub detector_changes: Vec<((i32, i32, i32), bool)>,
}

#[derive(Debug, Clone)]
pub struct WorldVehicle {
    pub entity_id: i32,
    pub uuid: Uuid,
    pub kind: VehicleKind,
    pub position: [f64; 3],
    pub velocity: [f64; 3],
    pub yaw_deg: f32,
    pub passengers: Vec<i32>,
    pub paddle_left: bool,
    pub paddle_right: bool,
    pub active_detector: Option<(i32, i32, i32)>,
}

impl WorldVehicle {
    pub fn new(entity_id: i32, kind: VehicleKind, position: [f64; 3], yaw_deg: f32) -> Self {
        Self {
            entity_id,
            uuid: Uuid::new_v4(),
            kind,
            position,
            velocity: [0.0, 0.0, 0.0],
            yaw_deg,
            passengers: Vec::new(),
            paddle_left: false,
            paddle_right: false,
            active_detector: None,
        }
    }

    pub fn add_passenger(&mut self, rider_eid: i32) -> bool {
        if self.passengers.contains(&rider_eid)
            || self.passengers.len() >= self.kind.max_passengers()
        {
            return false;
        }
        self.passengers.push(rider_eid);
        true
    }

    pub fn remove_passenger(&mut self, rider_eid: i32) -> bool {
        let prev = self.passengers.len();
        self.passengers.retain(|&id| id != rider_eid);
        self.passengers.len() != prev
    }

    /// Steps Boat or Minecart server simulation for one tick (`50 ms`).
    /// `rail_lookup(x, y, z)` returns `Some((bare_rail_name, shape_str, is_powered))` if a rail is at `(x, y, z)`.
    pub fn step_physics(
        &mut self,
        is_water_at: impl Fn(i32, i32, i32) -> bool,
        is_solid_at: impl Fn(i32, i32, i32) -> bool,
        rail_lookup: impl Fn(i32, i32, i32) -> Option<(&'static str, &'static str, bool)>,
    ) -> VehicleStepOutcome {
        let mut outcome = VehicleStepOutcome::default();
        let prev_pos = self.position;

        if self.kind.is_boat() {
            let bx = self.position[0].floor() as i32;
            let by = self.position[1].floor() as i32;
            let bz = self.position[2].floor() as i32;
            let in_water = is_water_at(bx, by, bz) || is_water_at(bx, by - 1, bz);
            if in_water {
                self.velocity[1] = 0.0;
                // Snap cleanly onto water surface height if slightly submerged
                if is_water_at(bx, by, bz) && !is_water_at(bx, by + 1, bz) {
                    let target_y = f64::from(by) + 0.45;
                    self.position[1] += (target_y - self.position[1]) * 0.35;
                }
            } else if !is_solid_at(bx, (self.position[1] - 0.05).floor() as i32, bz) {
                self.velocity[1] = (self.velocity[1] - 0.04).max(-0.5);
            } else {
                self.velocity[1] = 0.0;
            }

            let yaw_rad = f64::from(self.yaw_deg).to_radians();
            let fwd = [-yaw_rad.sin(), yaw_rad.cos()];
            if self.paddle_left && self.paddle_right {
                self.velocity[0] += fwd[0] * 0.04;
                self.velocity[2] += fwd[1] * 0.04;
            } else if self.paddle_left {
                self.yaw_deg = (self.yaw_deg + 4.0) % 360.0;
                self.velocity[0] += fwd[0] * 0.025;
                self.velocity[2] += fwd[1] * 0.025;
            } else if self.paddle_right {
                self.yaw_deg = (self.yaw_deg - 4.0).rem_euclid(360.0);
                self.velocity[0] += fwd[0] * 0.025;
                self.velocity[2] += fwd[1] * 0.025;
            }
            let drag = if in_water { 0.90 } else { 0.55 };
            self.velocity[0] *= drag;
            self.velocity[2] *= drag;
            self.position[0] += self.velocity[0];
            self.position[1] += self.velocity[1];
            self.position[2] += self.velocity[2];
        } else {
            // Minecart rail tracking & Powered/Detector/Activator rails
            let bx = self.position[0].floor() as i32;
            let mut by = self.position[1].floor() as i32;
            let bz = self.position[2].floor() as i32;
            let rail = rail_lookup(bx, by, bz).or_else(|| {
                if let Some(r) = rail_lookup(bx, by - 1, bz) {
                    by -= 1;
                    Some(r)
                } else {
                    None
                }
            });

            if let Some((bare, shape, is_powered)) = rail {
                if bare == "detector_rail" {
                    let cur = (bx, by, bz);
                    if self.active_detector != Some(cur) {
                        if let Some(old) = self.active_detector.take() {
                            outcome.detector_changes.push((old, false));
                        }
                        self.active_detector = Some(cur);
                        outcome.detector_changes.push((cur, true));
                    }
                } else if let Some(old) = self.active_detector.take() {
                    outcome.detector_changes.push((old, false));
                }

                if bare == "activator_rail" && is_powered && !self.passengers.is_empty() {
                    self.passengers.clear();
                    outcome.eject_riders = true;
                }

                // Track axis alignment
                let (ax, az) = match shape {
                    "east_west" | "ascending_east" | "ascending_west" => (1.0, 0.0),
                    "north_south" | "ascending_north" | "ascending_south" => (0.0, 1.0),
                    "north_east" | "south_west" => {
                        if self.velocity[0].abs() >= self.velocity[2].abs() {
                            (0.0, if shape == "north_east" { -1.0 } else { 1.0 })
                        } else {
                            (if shape == "north_east" { 1.0 } else { -1.0 }, 0.0)
                        }
                    }
                    "north_west" | "south_east" => {
                        if self.velocity[0].abs() >= self.velocity[2].abs() {
                            (0.0, if shape == "north_west" { -1.0 } else { 1.0 })
                        } else {
                            (if shape == "north_west" { -1.0 } else { 1.0 }, 0.0)
                        }
                    }
                    _ => (0.0, 1.0),
                };

                if ax != 0.0 {
                    self.position[2] = f64::from(bz) + 0.5;
                } else {
                    self.position[0] = f64::from(bx) + 0.5;
                }

                // Powered rail propulsion vs unpowered braking
                if bare == "powered_rail" {
                    if is_powered {
                        let sign_x = if self.velocity[0].abs() > 1e-4 {
                            self.velocity[0].signum()
                        } else {
                            let y_rad = f64::from(self.yaw_deg).to_radians();
                            if (-y_rad.sin()).abs() >= 1e-3 {
                                (-y_rad.sin()).signum()
                            } else {
                                1.0
                            }
                        };
                        let sign_z = if self.velocity[2].abs() > 1e-4 {
                            self.velocity[2].signum()
                        } else {
                            let y_rad = f64::from(self.yaw_deg).to_radians();
                            if y_rad.cos().abs() >= 1e-3 {
                                y_rad.cos().signum()
                            } else {
                                1.0
                            }
                        };
                        self.velocity[0] = (self.velocity[0] + ax * sign_x * 0.06).clamp(-0.4, 0.4);
                        self.velocity[2] = (self.velocity[2] + az * sign_z * 0.06).clamp(-0.4, 0.4);
                    } else {
                        self.velocity[0] *= 0.50;
                        self.velocity[2] *= 0.50;
                    }
                } else {
                    self.velocity[0] *= 0.96;
                    self.velocity[2] *= 0.96;
                }

                self.position[0] += self.velocity[0];
                self.position[2] += self.velocity[2];

                let frac_x = (self.position[0] - f64::from(bx)).clamp(0.0, 1.0);
                let frac_z = (self.position[2] - f64::from(bz)).clamp(0.0, 1.0);
                let ramp = match shape {
                    "ascending_east" => frac_x,
                    "ascending_west" => 1.0 - frac_x,
                    "ascending_south" => frac_z,
                    "ascending_north" => 1.0 - frac_z,
                    _ => 0.0,
                };
                self.position[1] = f64::from(by) + 0.0625 + ramp;
                self.velocity[1] = 0.0;
                if self.velocity[0].abs() > 0.005 || self.velocity[2].abs() > 0.005 {
                    self.yaw_deg =
                        ((-self.velocity[0]).atan2(self.velocity[2]).to_degrees()) as f32;
                }
            } else {
                if let Some(old) = self.active_detector.take() {
                    outcome.detector_changes.push((old, false));
                }
                if !is_solid_at(bx, (self.position[1] - 0.05).floor() as i32, bz) {
                    self.velocity[1] = (self.velocity[1] - 0.04).max(-0.5);
                } else {
                    self.velocity[1] = 0.0;
                }
                self.velocity[0] *= 0.65;
                self.velocity[2] *= 0.65;
                self.position[0] += self.velocity[0];
                self.position[1] += self.velocity[1];
                self.position[2] += self.velocity[2];
            }
        }

        let moved2 = (self.position[0] - prev_pos[0]).powi(2)
            + (self.position[1] - prev_pos[1]).powi(2)
            + (self.position[2] - prev_pos[2]).powi(2);
        outcome.moved = moved2 > 1e-6;
        outcome
    }
}
