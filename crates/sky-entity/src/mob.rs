use sky_data::generated_entities::id as entity_id;
use sky_data::generated_items::id as item_id;
use uuid::Uuid;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MobKind {
    Pig,
    Cow,
    Sheep,
    Chicken,
    Zombie,
    Skeleton,
    Spider,
    Creeper,
    Horse,
    Donkey,
    Mule,
}

impl MobKind {
    pub fn from_name(name: &str) -> Option<Self> {
        match name
            .trim()
            .strip_prefix("minecraft:")
            .unwrap_or(name)
            .to_ascii_lowercase()
            .as_str()
        {
            "pig" => Some(Self::Pig),
            "cow" => Some(Self::Cow),
            "sheep" => Some(Self::Sheep),
            "chicken" => Some(Self::Chicken),
            "zombie" => Some(Self::Zombie),
            "skeleton" => Some(Self::Skeleton),
            "spider" => Some(Self::Spider),
            "creeper" => Some(Self::Creeper),
            "horse" => Some(Self::Horse),
            "donkey" => Some(Self::Donkey),
            "mule" => Some(Self::Mule),
            _ => None,
        }
    }

    pub const fn protocol_entity_type(self) -> i32 {
        match self {
            Self::Pig => entity_id::PIG as i32,
            Self::Cow => entity_id::COW as i32,
            Self::Sheep => entity_id::SHEEP as i32,
            Self::Chicken => entity_id::CHICKEN as i32,
            Self::Zombie => entity_id::ZOMBIE as i32,
            Self::Skeleton => entity_id::SKELETON as i32,
            Self::Spider => entity_id::SPIDER as i32,
            Self::Creeper => entity_id::CREEPER as i32,
            Self::Horse => entity_id::HORSE as i32,
            Self::Donkey => entity_id::DONKEY as i32,
            Self::Mule => entity_id::MULE as i32,
        }
    }

    pub const fn max_health(self) -> f32 {
        match self {
            Self::Pig => 10.0,
            Self::Cow => 10.0,
            Self::Sheep => 8.0,
            Self::Chicken => 4.0,
            Self::Zombie | Self::Skeleton | Self::Creeper | Self::Donkey | Self::Mule => 20.0,
            Self::Spider => 16.0,
            Self::Horse => 22.0,
        }
    }

    pub const fn is_equine(self) -> bool {
        matches!(self, Self::Horse | Self::Donkey | Self::Mule)
    }

    pub const fn is_chested_equine(self) -> bool {
        matches!(self, Self::Donkey | Self::Mule)
    }

    pub const fn is_hostile(self) -> bool {
        matches!(
            self,
            Self::Zombie | Self::Skeleton | Self::Spider | Self::Creeper
        )
    }

    pub const fn chase_speed(self) -> f64 {
        match self {
            Self::Spider => 0.145,
            Self::Zombie | Self::Creeper => 0.115,
            Self::Skeleton => 0.105,
            _ => 0.065,
        }
    }

    pub const fn melee_damage(self) -> f32 {
        match self {
            Self::Creeper => 6.0,
            Self::Zombie => 3.0,
            Self::Spider | Self::Skeleton => 2.5,
            _ => 0.0,
        }
    }

    /// Survival loot `(item_id, count)` dropped when this mob is defeated.
    pub const fn death_loot(self) -> (u32, u8) {
        match self {
            Self::Pig => (item_id::PORKCHOP, 2),
            Self::Cow => (item_id::BEEF, 2),
            Self::Sheep => (item_id::WHITE_WOOL, 1),
            Self::Chicken => (item_id::FEATHER, 2),
            Self::Zombie => (item_id::ROTTEN_FLESH, 2),
            Self::Skeleton => (item_id::BONE, 2),
            Self::Spider => (item_id::STRING, 2),
            Self::Creeper => (item_id::GUNPOWDER, 2),
            Self::Horse | Self::Donkey | Self::Mule => (item_id::LEATHER, 2),
        }
    }

    /// Vanilla XP points dropped when an adult mob of this kind is killed.
    pub const fn death_xp(self) -> i32 {
        match self {
            Self::Zombie | Self::Skeleton | Self::Spider | Self::Creeper => 5,
            Self::Pig
            | Self::Cow
            | Self::Sheep
            | Self::Chicken
            | Self::Horse
            | Self::Donkey
            | Self::Mule => 2,
        }
    }

    pub const fn is_breedable(self) -> bool {
        matches!(
            self,
            Self::Pig | Self::Cow | Self::Sheep | Self::Chicken | Self::Horse | Self::Donkey
        )
    }

    /// Checks whether `item` is Vanilla breeding food for this passive animal.
    pub const fn is_breeding_food(self, item: u32) -> bool {
        match self {
            Self::Cow | Self::Sheep => item == item_id::WHEAT,
            Self::Pig => {
                item == item_id::CARROT || item == item_id::POTATO || item == item_id::BEETROOT
            }
            Self::Chicken => item == item_id::WHEAT_SEEDS || item == item_id::BEETROOT_SEEDS,
            Self::Horse | Self::Donkey => {
                item == item_id::GOLDEN_CARROT || item == item_id::GOLDEN_APPLE
            }
            Self::Mule => false,
            _ => false,
        }
    }
}

/// Active server-side mob ticked inside its Folia spatial region.
#[derive(Debug, Clone)]
pub struct WorldMob {
    pub entity_id: i32,
    pub uuid: Uuid,
    pub kind: MobKind,
    pub position: [f64; 3],
    pub yaw_deg: f32,
    pub health: f32,
    pub is_baby: bool,
    pub grow_up_ticks: u32,
    pub love_ticks: u16,
    pub breed_cooldown: u32,
    pub sheared: bool,
    pub regrow_wool_ticks: u32,
    pub tamed: bool,
    pub temper: u8,
    pub horse_variant: i32,
    pub has_chest: bool,
    pub saddle_equipped: bool,
    pub horse_armor_item: u32,
    pub rider_entity_id: Option<i32>,
    pub leash_holder_eid: Option<i32>,
}

impl WorldMob {
    pub const BABY_GROW_TICKS: u32 = 24_000;
    pub const LOVE_DURATION_TICKS: u16 = 600;
    pub const BREED_COOLDOWN_TICKS: u32 = 6_000;
    pub const WOOL_REGROW_TICKS: u32 = 1_200;

    pub fn new(entity_id: i32, kind: MobKind, position: [f64; 3]) -> Self {
        Self {
            entity_id,
            uuid: Uuid::new_v4(),
            kind,
            position,
            yaw_deg: 0.0,
            health: kind.max_health(),
            is_baby: false,
            grow_up_ticks: 0,
            love_ticks: 0,
            breed_cooldown: 0,
            sheared: false,
            regrow_wool_ticks: 0,
            tamed: false,
            temper: 0,
            horse_variant: entity_id.abs() % 7,
            has_chest: false,
            saddle_equipped: false,
            horse_armor_item: 0,
            rider_entity_id: None,
            leash_holder_eid: None,
        }
    }

    /// Returns `true` if feeding/riding increased temper enough to tame an untamed Horse/Donkey/Mule.
    pub fn try_tame_step(&mut self, temper_gain: u8) -> bool {
        if !self.kind.is_equine() || self.is_baby || self.tamed {
            return false;
        }
        self.temper = self.temper.saturating_add(temper_gain);
        if self.temper >= 100 {
            self.tamed = true;
            return true;
        }
        false
    }

    /// Feeds taming/healing equine food (`wheat`, `sugar`, `apple`, `hay_block`, `golden_carrot`, `golden_apple`).
    pub fn try_feed_equine(&mut self, item: u32) -> bool {
        if !self.kind.is_equine() {
            return false;
        }
        let (heal, gain) = match item {
            item_id::SUGAR => (1.0, 25u8),
            item_id::WHEAT => (2.0, 25),
            item_id::APPLE => (3.0, 34),
            item_id::GOLDEN_CARROT => (4.0, 50),
            item_id::GOLDEN_APPLE => (10.0, 100),
            item_id::HAY_BLOCK => (20.0, 100),
            _ => return false,
        };
        self.health = (self.health + heal).min(self.kind.max_health());
        self.try_tame_step(gain);
        true
    }

    pub const fn horse_armor_item_valid(item: u32) -> bool {
        matches!(
            item,
            item_id::LEATHER_HORSE_ARMOR
                | item_id::COPPER_HORSE_ARMOR
                | item_id::IRON_HORSE_ARMOR
                | item_id::GOLDEN_HORSE_ARMOR
                | item_id::DIAMOND_HORSE_ARMOR
        )
    }

    /// Pulls a leashed mob smoothly toward `holder_pos`.
    /// Returns `(moved, snapped)` where `snapped == true` when distance exceeds `10.0` blocks.
    pub fn step_leash_pull(&mut self, holder_pos: [f64; 3]) -> (bool, bool) {
        let dx = holder_pos[0] - self.position[0];
        let dy = holder_pos[1] - self.position[1];
        let dz = holder_pos[2] - self.position[2];
        let dist = (dx * dx + dy * dy + dz * dz).sqrt();
        if dist > 10.0 {
            self.leash_holder_eid = None;
            return (false, true);
        }
        if dist > 4.0 {
            let pull = ((dist - 3.5) * 0.14).clamp(0.08, 0.45);
            self.position[0] += (dx / dist) * pull;
            self.position[2] += (dz / dist) * pull;
            self.position[1] = holder_pos[1];
            self.yaw_deg = ((-dx).atan2(dz).to_degrees()) as f32;
            return (true, false);
        }
        (false, false)
    }

    pub fn new_baby(entity_id: i32, kind: MobKind, position: [f64; 3]) -> Self {
        let mut mob = Self::new(entity_id, kind, position);
        mob.is_baby = true;
        mob.grow_up_ticks = Self::BABY_GROW_TICKS;
        mob
    }

    /// Feeds breeding food to this passive animal.
    /// Returns `Some(true)` if adult entered love mode, `Some(false)` if baby growth was accelerated, or `None` if rejected.
    pub fn try_feed_breeding_food(&mut self, item: u32) -> Option<bool> {
        if !self.kind.is_breeding_food(item) {
            return None;
        }
        if self.is_baby {
            let reduce = (self.grow_up_ticks / 10).max(200);
            self.grow_up_ticks = self.grow_up_ticks.saturating_sub(reduce);
            if self.grow_up_ticks == 0 {
                self.is_baby = false;
            }
            return Some(false);
        }
        if self.breed_cooldown > 0 || self.love_ticks > 0 {
            return None;
        }
        self.love_ticks = Self::LOVE_DURATION_TICKS;
        Some(true)
    }

    /// Shears an adult unsheared sheep, returning wool count (`1..=3`) when successful.
    pub fn try_shear(&mut self, rng_seed: u64) -> Option<u8> {
        if self.kind != MobKind::Sheep || self.is_baby || self.sheared {
            return None;
        }
        self.sheared = true;
        self.regrow_wool_ticks = Self::WOOL_REGROW_TICKS;
        Some(1 + ((rng_seed % 3) as u8))
    }

    /// Advances baby growth, love timer, breeding cooldown, and sheep wool regrowth by 1 tick.
    /// Returns `true` if visible entity metadata (`is_baby` or `sheared`) changed.
    pub fn tick_life_timers(&mut self) -> bool {
        let mut meta_changed = false;
        if self.is_baby {
            self.grow_up_ticks = self.grow_up_ticks.saturating_sub(1);
            if self.grow_up_ticks == 0 {
                self.is_baby = false;
                meta_changed = true;
            }
        }
        if self.love_ticks > 0 {
            self.love_ticks -= 1;
        }
        if self.breed_cooldown > 0 {
            self.breed_cooldown -= 1;
        }
        if self.sheared {
            self.regrow_wool_ticks = self.regrow_wool_ticks.saturating_sub(1);
            if self.regrow_wool_ticks == 0 {
                self.sheared = false;
                meta_changed = true;
            }
        }
        meta_changed
    }

    /// Steps deterministic wandering / hostile-pursuit AI for one tick (`50 ms`).
    pub fn step_ai(
        &mut self,
        tick_number: u64,
        nearest_survival_player: Option<[f64; 3]>,
        surface_y_fn: impl Fn(i32, i32) -> i32,
    ) -> bool {
        let mut target_dir: Option<(f64, f64, f64)> = None;

        if self.kind.is_hostile()
            && let Some(ppos) = nearest_survival_player
        {
            let dx = ppos[0] - self.position[0];
            let dz = ppos[2] - self.position[2];
            let dist = (dx * dx + dz * dz).sqrt();
            if (1.1..22.0).contains(&dist) {
                target_dir = Some((dx / dist, dz / dist, self.kind.chase_speed()));
            }
        }

        if target_dir.is_none() {
            let phase = (tick_number.wrapping_add(self.entity_id as u64 * 37)) % 120;
            if phase < 50 {
                let angle_rad = (((tick_number / 120)
                    .wrapping_mul(2654435761)
                    .wrapping_add(self.entity_id as u64 * 97))
                    % 360) as f64
                    * std::f64::consts::PI
                    / 180.0;
                target_dir = Some((angle_rad.cos(), angle_rad.sin(), 0.065));
            }
        }

        let Some((vx, vz, speed)) = target_dir else {
            return false;
        };

        let nx = self.position[0] + vx * speed;
        let nz = self.position[2] + vz * speed;
        let ground_y = surface_y_fn(nx.floor() as i32, nz.floor() as i32) + 1;
        if (ground_y as f64 - self.position[1]).abs() > 1.25 {
            return false;
        }
        self.position = [nx, ground_y as f64, nz];
        self.yaw_deg = (vz.atan2(vx).to_degrees() as f32) - 90.0;
        true
    }
}
