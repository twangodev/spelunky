use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

pub const TICK_RATE: u32 = 30;
/// Versioned replay/record identity for this simulation contract.
pub const SIMULATION_VERSION: u32 = 2;
pub const HISTORICAL_SIMULATION_VERSION: u32 = 1;
pub const TILE_SIZE: f64 = 16.0;
pub const VIEW_WIDTH: f64 = 320.0;
pub const VIEW_HEIGHT: f64 = 240.0;

/// The source collision functions explicitly select either bounding boxes or
/// the target sprite's precise mask. Rectangle sprites use their box in both.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub enum CollisionPrecision {
    #[default]
    BoundingBox,
    Precise,
}

#[derive(Debug, Default, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Vec2 {
    pub x: f64,
    pub y: f64,
}
impl Vec2 {
    pub const fn new(x: f64, y: f64) -> Self {
        Self { x, y }
    }
    pub(crate) fn tile_center(x: usize, y: usize) -> Self {
        Self::new(x as f64 * TILE_SIZE + 8.0, y as f64 * TILE_SIZE + 8.0)
    }
    #[must_use]
    pub(crate) const fn offset(self, dx: f64, dy: f64) -> Self {
        Self::new(self.x + dx, self.y + dy)
    }
    pub(crate) const fn square_corners(self, half: f64) -> [Self; 2] {
        [self.offset(-half, -half), self.offset(half, half)]
    }
    pub fn distance(self, other: Self) -> f64 {
        (self.x - other.x).hypot(self.y - other.y)
    }
    pub(crate) fn distance_squared(self, other: Self) -> f64 {
        let dx = self.x - other.x;
        let dy = self.y - other.y;
        dx * dx + dy * dy
    }
    pub fn lerp(self, other: Self, alpha: f64) -> Self {
        Self::new(
            self.x + (other.x - self.x) * alpha,
            self.y + (other.y - self.y) * alpha,
        )
    }
}

impl std::ops::Add for Vec2 {
    type Output = Self;

    fn add(self, rhs: Self) -> Self {
        self.offset(rhs.x, rhs.y)
    }
}

impl std::ops::AddAssign for Vec2 {
    fn add_assign(&mut self, rhs: Self) {
        *self = *self + rhs;
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Rect {
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
}
impl Rect {
    pub const fn new(x: f64, y: f64, w: f64, h: f64) -> Self {
        Self { x, y, w, h }
    }
    pub(crate) fn axis_line_bounds(first: Vec2, second: Vec2) -> Option<Self> {
        if !first.x.is_finite()
            || !first.y.is_finite()
            || !second.x.is_finite()
            || !second.y.is_finite()
            || (first.x != second.x && first.y != second.y)
        {
            return None;
        }
        Some(Self::new(
            first.x.min(second.x),
            first.y.min(second.y),
            (first.x - second.x).abs() + 1.0,
            (first.y - second.y).abs() + 1.0,
        ))
    }

    pub fn intersects(self, other: Self) -> bool {
        self.is_valid()
            && other.is_valid()
            && self.x < other.x + other.w
            && self.x + self.w > other.x
            && self.y < other.y + other.h
            && self.y + self.h > other.y
    }
    pub fn contains(self, point: Vec2) -> bool {
        self.is_valid()
            && point.x >= self.x
            && point.x < self.x + self.w
            && point.y >= self.y
            && point.y < self.y + self.h
    }
    /// GameMaker's distance_to_object measures between inclusive bounding boxes.
    pub(crate) fn mask_distance(self, other: Self) -> f64 {
        if !self.is_valid() || !other.is_valid() {
            return f64::INFINITY;
        }
        let dx = (self.x - (other.x + other.w - 1.0))
            .max(other.x - (self.x + self.w - 1.0))
            .max(0.0);
        let dy = (self.y - (other.y + other.h - 1.0))
            .max(other.y - (self.y + self.h - 1.0))
            .max(0.0);
        dx.hypot(dy)
    }
    /// Empty, inverted and nonfinite geometry must never collide.
    pub fn is_valid(self) -> bool {
        self.x.is_finite()
            && self.y.is_finite()
            && self.w.is_finite()
            && self.h.is_finite()
            && self.w > 0.0
            && self.h > 0.0
            && (self.x + self.w).is_finite()
            && (self.y + self.h).is_finite()
    }
}

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum RulesPreset {
    #[default]
    Classic,
    Assisted,
}

macro_rules! input_frame {
    ($( $(#[$attr:meta])* $kind:ident $field:ident, )+) => {
        /// Edges last until the host consumes a simulation tick.
        #[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
        pub struct InputFrame {
            $( $(#[$attr])* pub $field: bool, )+
        }

        impl InputFrame {
            #[must_use]
            pub fn merged(self, other: Self) -> Self {
                Self { $($field: self.$field || other.$field,)+ }
            }

            pub fn clear_edges(&mut self) {
                $( input_frame!(@clear self.$field, $kind); )+
            }

            pub(crate) fn button_mut(&mut self, name: &str) -> Option<&mut bool> {
                match name {
                    $( stringify!($field) => Some(&mut self.$field), )+
                    _ => None,
                }
            }
        }
    };
    (@clear $field:expr, edge) => { $field = false };
    (@clear $field:expr, held) => {};
}

input_frame! {
    held left,
    held right,
    /// Independent device edges, ORed by the host like Classic's control scripts.
    #[serde(default)]
    edge left_released,
    #[serde(default)]
    edge right_released,
    held up,
    #[serde(default)]
    edge up_pressed,
    #[serde(default)]
    edge down_pressed,
    held down,
    held run,
    held jump,
    edge jump_pressed,
    edge jump_released,
    held attack,
    edge attack_pressed,
    #[serde(default)]
    edge attack_released,
    #[serde(default)]
    edge start_pressed,
    /// Physical keyboard Enter/Escape edges used by the authored credits
    /// controllers, which do not treat controller Start as a skip action.
    #[serde(default)]
    edge credits_keyboard_skip_pressed,
    /// Fresh physical M, independent from remappable player actions.
    #[serde(default)]
    edge music_pressed,
    edge bomb_pressed,
    edge rope_pressed,
    edge flare_pressed,
    edge cycle_pressed,
    edge pay_pressed,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum PlayerState {
    Standing,
    Running,
    Ducking,
    LookingUp,
    Climbing,
    Jumping,
    Falling,
    Hanging,
    Stunned,
    Dead,
}

struct CollisionSource<'a> {
    object: &'a str,
    scale: Vec2,
    screen_radians: f64,
    source_degrees: Option<f64>,
}

impl<'a> CollisionSource<'a> {
    fn from_data(
        object: &'a str,
        data: &BTreeMap<String, f64>,
        fallback_angle: impl FnOnce() -> (f64, Option<f64>),
    ) -> Self {
        let (screen_radians, source_degrees) = match data.get("image_angle").copied() {
            Some(degrees) => (-degrees.to_radians(), Some(degrees)),
            None => fallback_angle(),
        };
        Self {
            object,
            scale: Vec2::new(
                data.get("image_xscale").copied().unwrap_or(1.0),
                data.get("image_yscale").copied().unwrap_or(1.0),
            ),
            screen_radians,
            source_degrees,
        }
    }

    fn bounds(self, sprite: &str, pos: Vec2, frame: f64) -> Rect {
        crate::catalog::instance_sprite_bounds(
            self.object,
            sprite,
            pos,
            frame,
            self.scale,
            self.screen_radians,
        )
    }

    fn point_bounds(self, sprite: &str, pos: Vec2, frame: f64) -> Rect {
        if self.screen_radians == 0.0
            && let Some(bounds) = crate::catalog::unit_unrotated_point_bounds(
                self.object,
                sprite,
                pos,
                frame,
                self.scale,
            )
        {
            return bounds;
        }
        self.mask(sprite, pos, frame).point_bounds()
    }

    fn mask(self, sprite: &str, pos: Vec2, frame: f64) -> crate::catalog::CollisionMask {
        crate::catalog::instance_mask_with_source_angle(
            self.object,
            sprite,
            pos,
            frame,
            self.scale,
            self.screen_radians,
            self.source_degrees,
        )
    }
}

macro_rules! numeric_properties {
    ($visibility:vis value_or) => {
        /// Returns the numeric value for a key, or zero if the key is absent.
        pub fn value(&self, key: &str) -> f64 {
            self.value_or(key, 0.0)
        }

        /// Returns the numeric value for a key, or the fallback if the key is absent.
        $visibility fn value_or(&self, key: &str, fallback: f64) -> f64 {
            self.data.get(key).copied().unwrap_or(fallback)
        }

        pub(crate) fn set_value(&mut self, key: &str, value: f64) {
            self.data.insert(key.into(), value);
        }
    };
}

macro_rules! sprite_instance {
    () => {
        pub fn place_at(&mut self, position: Vec2) {
            self.pos = position;
            self.previous_pos = position;
        }

        pub fn set_sprite(&mut self, next: &str) {
            crate::animation::assign(&mut self.sprite, &mut self.animation, next);
        }

        pub fn image_speed(&self) -> f64 {
            self.value_or("animation_speed", 1.0)
        }

        pub fn set_image_speed(&mut self, speed: f64) {
            self.set_value("animation_speed", speed);
        }

        /// Collision-event mask from the current sprite and object, independent
        /// of movement overrides in `data["collision_*"]` used by [`Self::bounds`].
        pub fn sprite_bounds(&self) -> Rect {
            self.collision_source()
                .bounds(&self.sprite, self.pos, self.animation)
        }

        pub fn mask_contains(&self, point: Vec2, precision: CollisionPrecision) -> bool {
            self.collision_mask().contains(point, precision)
        }

        pub fn mask_intersects(&self, rect: Rect, precision: CollisionPrecision) -> bool {
            self.collision_mask().intersects(rect, precision)
        }

        /// Raw inclusive corners, including reversed corners and point queries.
        pub(crate) fn mask_bbox_overlaps(&self, [first, second]: [Vec2; 2]) -> bool {
            self.collision_mask()
                .intersects_rectangle_bbox(first, second)
        }

        pub(crate) fn collision_mask(&self) -> crate::catalog::CollisionMask {
            self.collision_mask_at(self.pos)
        }

        pub(crate) fn collision_point_bounds(&self) -> Rect {
            self.collision_source()
                .point_bounds(&self.sprite, self.pos, self.animation)
        }

        /// `instance_place` changes only the queried origin, retaining the current
        /// loaded sprite mask, animation frame, and source Draw transform.
        pub(crate) fn collision_mask_at(&self, pos: Vec2) -> crate::catalog::CollisionMask {
            self.collision_source()
                .mask(&self.sprite, pos, self.animation)
        }
    };
}

#[derive(Debug, Clone, Serialize, Deserialize, better_default::Default)]
pub struct Player {
    #[serde(default = "crate::dispatcher::initially_active")]
    #[default(crate::dispatcher::initially_active())]
    pub engine_active: bool,
    #[default(Player::START_POSITION)]
    pub pos: Vec2,
    #[default(Player::START_POSITION)]
    pub previous_pos: Vec2,
    pub vel: Vec2,
    #[default(1)]
    pub facing: i8,
    #[default(PlayerState::Falling)]
    pub state: PlayerState,
    pub grounded: bool,
    #[default(4.0)]
    pub health: f64,
    /// Session-only opt-in cheat. Imported games always start without it.
    #[serde(skip)]
    pub cheat_invulnerable: bool,
    #[default(4.0)]
    pub bombs: f64,
    #[default(4.0)]
    pub ropes: f64,
    pub money: u32,
    pub equipment: BTreeSet<String>,
    pub held: Option<u64>,
    /// Source pickupItemType: inventory cycling stores a type, never an actor.
    #[serde(default)]
    pub pickup_item_type: String,
    pub invincible: u32,
    pub stun: u32,
    pub animation: f64,
    #[default("sStandLeft".into())]
    pub sprite: String,
    pub attack_timer: u32,
    pub jump_time: u32,
    pub coyote_ticks: u32,
    pub buffered_jump_ticks: u32,
    pub selected: u8,
    #[default(BTreeMap::from([("whoaTimer".into(), 0.0), ("whoaTimerMax".into(), 30.0)]))]
    pub data: BTreeMap<String, f64>,
    #[serde(default = "crate::dispatcher::unset_alarms")]
    #[default(crate::dispatcher::unset_alarms())]
    pub alarms: [i32; 12],
}
impl Player {
    const START_POSITION: Vec2 = Vec2::new(40.0, 40.0);

    numeric_properties!(pub(crate) value_or);

    pub(crate) fn is_visible(&self) -> bool {
        self.value("hidden") == 0.0 && self.data.get("visible") != Some(&0.0)
    }

    pub(crate) fn clear_held_item(&mut self) {
        self.held = None;
        self.pickup_item_type.clear();
    }

    pub(crate) fn clear_held_item_if(&mut self, id: u64) {
        if self.held == Some(id) {
            self.clear_held_item();
        }
    }

    pub(crate) fn detach_held_instance(&mut self, id: u64) {
        self.held = self.held.filter(|&held| held != id);
    }

    pub(crate) fn controller_active(&self) -> bool {
        self.data.get("active") != Some(&0.0)
    }

    pub(crate) fn lose_health(&mut self, amount: i32) {
        if !self.cheat_invulnerable {
            self.health -= f64::from(amount);
        }
    }

    /// oPlayer1's source hurt block excludes every character's exit sprite,
    /// independently of the invincibility countdown used by contact damage.
    pub fn is_exiting(&self) -> bool {
        matches!(
            self.sprite.as_str(),
            "sPExit" | "sDamselExit" | "sTunnelExit"
        )
    }

    /// Classic stores the stunned flag independently from its countdown.
    /// Throws can remain stunned in flight after the countdown reaches zero.
    pub fn is_stunned(&self) -> bool {
        self.stun > 0 || self.state == PlayerState::Stunned || self.value("source_stunned") != 0.0
    }

    sprite_instance!();

    fn collision_source(&self) -> CollisionSource<'_> {
        CollisionSource::from_data("oPlayer1", &self.data, || (-0.0, None))
    }

    pub fn bounds(&self) -> Rect {
        let half = self.value_or("collision_half_width", 5.0);
        let top = self.value_or("collision_top", -8.0);
        Rect::new(self.pos.x - half, self.pos.y + top, half * 2.0, 8.0 - top)
    }
    pub fn has(&self, name: &str) -> bool {
        self.equipment.contains(name)
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Entity {
    pub id: u64,
    #[serde(default)]
    pub creation_serial: u64,
    pub object: String,
    pub sprite: String,
    pub pos: Vec2,
    pub previous_pos: Vec2,
    pub vel: Vec2,
    pub facing: i8,
    pub health: i32,
    pub state: i32,
    pub timer: u32,
    pub age: u32,
    pub animation: f64,
    pub alive: bool,
    pub solid: bool,
    pub held: bool,
    pub data: BTreeMap<String, f64>,
    pub text: BTreeMap<String, String>,
    #[serde(default = "crate::dispatcher::unset_alarms")]
    pub alarms: [i32; 12],
    #[serde(default = "crate::dispatcher::initially_active")]
    pub engine_active: bool,
}
impl Entity {
    /// Changing state and sprite preserves the current image index.
    pub(crate) fn enter_animated_state(&mut self, state: i32, sprite: &str) {
        self.state = state;
        self.set_sprite(sprite);
    }

    pub(crate) fn enter_timed_state(&mut self, state: i32, ticks: u32) {
        self.state = state;
        self.timer = ticks;
    }

    /// A delay of one consumes this Step. The action runs on the next Step.
    pub(crate) fn tick_delay(&mut self) -> bool {
        let ready_on_entry = self.timer == 0;
        self.timer = self.timer.saturating_sub(1);
        ready_on_entry
    }

    pub(crate) fn is_active_member_of(&self, family: &str) -> bool {
        self.alive && self.engine_active && crate::catalog::is_a(&self.object, family)
    }

    pub(crate) fn is_visible(&self) -> bool {
        self.data.get("visible").map_or_else(
            || crate::catalog::object(&self.object).is_some_and(|object| object.visible),
            |&value| value != 0.0,
        )
    }

    /// Source Collision event overlap, distinct from explicit rectangle/point
    /// query precision and from the platform engine's movement dimensions.
    pub fn event_intersects(&self, other: &Entity) -> bool {
        self.collision_mask()
            .intersects_mask(&other.collision_mask())
    }

    pub(crate) fn mask_distance_to_player(&self, player: &Player) -> f64 {
        self.collision_point_bounds()
            .mask_distance(player.collision_point_bounds())
    }

    sprite_instance!();

    fn collision_source(&self) -> CollisionSource<'_> {
        CollisionSource::from_data(&self.object, &self.data, || match self.object.as_str() {
            "oArrow" | "oFishBone" => {
                let radians = self.value("rotation");
                (radians, Some(-radians.to_degrees()))
            }
            _ => (0.0, None),
        })
    }

    pub fn new(id: u64, object: impl Into<String>, pos: Vec2) -> Self {
        let object = object.into();
        let sprite = crate::catalog::sprite(&object)
            .map(str::to_owned)
            .unwrap_or_else(|| format!("s{}", object.strip_prefix('o').unwrap_or(&object)));
        let solid = crate::catalog::is_solid(&object);
        // oHawkmanWorship is parentless and has no Draw override. Every birth
        // keeps the engine's default positive sprite scale; port-facing is not
        // a source Draw property. Explicit later scale overrides remain valid.
        let data = if object == "oHawkmanWorship" {
            BTreeMap::from([("image_xscale".into(), 1.0)])
        } else {
            BTreeMap::new()
        };
        Self {
            id,
            creation_serial: 0,
            object,
            sprite,
            pos,
            previous_pos: pos,
            vel: Vec2::default(),
            facing: 1,
            health: 1,
            state: 0,
            timer: 0,
            age: 0,
            animation: 0.0,
            alive: true,
            solid,
            held: false,
            data,
            text: BTreeMap::new(),
            alarms: crate::dispatcher::unset_alarms(),
            engine_active: true,
        }
    }

    const ITEM_BOUND_KEYS: [&str; 4] = ["bboxLeft", "bboxTop", "bboxRight", "bboxBottom"];

    pub(crate) fn set_item_bounds(&mut self, bounds: [f64; 4]) {
        for (key, value) in Self::ITEM_BOUND_KEYS.into_iter().zip(bounds) {
            self.set_value(key, value);
        }
    }

    pub(crate) fn ensure_item_bounds(&mut self, defaults: [f64; 4]) {
        for (key, value) in Self::ITEM_BOUND_KEYS.into_iter().zip(defaults) {
            self.set_default(key, value);
        }
    }

    /// Set movement bounds as left, top, right, and bottom offsets from the origin.
    pub(crate) fn set_movement_bounds(&mut self, [left, top, right, bottom]: [f64; 4]) {
        self.set_value("collision_left", left);
        self.set_value("collision_top", top);
        self.set_value("collision_right", right);
        self.set_value("collision_bottom", bottom);
    }

    pub fn bounds(&self) -> Rect {
        if let (Some(l), Some(t), Some(r), Some(b)) = (
            self.data.get("collision_left"),
            self.data.get("collision_top"),
            self.data.get("collision_right"),
            self.data.get("collision_bottom"),
        ) {
            Rect::new(self.pos.x + l, self.pos.y + t, r - l, b - t)
        } else {
            crate::catalog::bounds(&self.object, self.pos)
        }
    }

    numeric_properties!(pub value_or);

    #[must_use]
    pub(crate) fn begin_create(&mut self, marker: &str) -> bool {
        if self.value(marker) != 0.0 {
            return false;
        }
        self.set_value(marker, 1.0);
        true
    }

    pub(crate) fn set_default(&mut self, key: &str, value: f64) {
        self.data.entry(key.into()).or_insert(value);
    }

    pub(crate) fn is_live_terrain_metadata_in_cell(&self, x: usize, y: usize) -> bool {
        self.alive
            && self.object == "oTerrainMetadata"
            && (self.pos.x / TILE_SIZE).floor() as usize == x
            && (self.pos.y / TILE_SIZE).floor() as usize == y
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, better_default::Default)]
pub struct Tile {
    pub object: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source_metadata_id: Option<u64>,
    #[serde(default)]
    pub creation_serial: u64,
    #[serde(default = "crate::dispatcher::unset_alarms")]
    #[default(crate::dispatcher::unset_alarms())]
    pub alarms: [i32; 12],
    #[serde(default = "crate::dispatcher::initially_active")]
    #[default(crate::dispatcher::initially_active())]
    pub engine_active: bool,
}
impl Tile {
    pub fn new(object: impl Into<String>) -> Self {
        Self {
            object: object.into(),
            ..Self::default()
        }
    }
    fn collision_mask(
        &self,
        origin: Vec2,
        sprite: Option<(&str, f64)>,
    ) -> crate::catalog::CollisionMask {
        let (sprite, animation) =
            sprite.unwrap_or_else(|| (crate::catalog::sprite(&self.object).unwrap_or(""), 0.0));
        crate::catalog::instance_mask(
            &self.object,
            sprite,
            origin,
            animation,
            Vec2::new(1.0, 1.0),
            0.0,
        )
    }
    pub fn is_solid(&self) -> bool {
        crate::catalog::is_solid(&self.object)
    }
    pub fn is_ladder(&self) -> bool {
        crate::catalog::is_a(&self.object, "oLadder")
            || crate::catalog::is_a(&self.object, "oLadderTop")
    }
    pub fn is_destructible(&self) -> bool {
        self.is_solid() && !matches!(self.object.as_str(), "oHardBlock" | "oLavaSolid")
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Area {
    Mines = 0,
    Jungle = 1,
    Ice = 2,
    Temple = 3,
    Boss = 4,
}
impl Area {
    pub fn for_level(level: u32) -> Self {
        match level {
            0..=4 => Self::Mines,
            5..=8 => Self::Jungle,
            9..=12 => Self::Ice,
            13..=15 => Self::Temple,
            _ => Self::Boss,
        }
    }

    pub(crate) fn classic_level_type(self) -> u32 {
        self as u32
    }
}

/// An adapter-local graphic handle. This is neither an actor ID nor the
/// original engine's numeric tile_add result/counter.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct GeneratedGraphicTileHandle(u64);

/// Fully supplied graphics state, independent of solid grid/actor storage.
/// The source setup sink supplies converted integral crop coordinates; retaining
/// f64 here does not implement the native conversion/Variant protocol.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct GeneratedGraphicTileSpec {
    pub background: String,
    pub source: [f64; 4],
    pub position: Vec2,
    pub depth: f64,
    pub scale: Vec2,
    pub color: u32,
    pub alpha: f64,
    pub visible: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct GeneratedGraphicTile {
    pub handle: GeneratedGraphicTileHandle,
    pub graphic: GeneratedGraphicTileSpec,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum GraphicTileAllocationError {
    #[error("generated graphic adapter handle space exhausted")]
    HandleExhausted,
}

fn is_default<T: Default + PartialEq>(value: &T) -> bool {
    *value == T::default()
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct World {
    pub width: usize,
    pub height: usize,
    pub tiles: Vec<Tile>,
    pub entities: Vec<Entity>,
    /// Source-generated tile graphics, never registered actors or collision cells.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub generated_graphic_tiles: Vec<GeneratedGraphicTile>,
    /// World-scoped adapter sequence; unrelated to any native per-room counter.
    #[serde(default, skip_serializing_if = "is_default")]
    generated_graphic_serial: u64,
    pub entrance: Vec2,
    pub exit: Vec2,
    pub area: Area,
    pub level: u32,
    pub dark: bool,
    pub name: String,
    pub next_id: u64,
    #[serde(default)]
    pub creation_serial: u64,
    #[serde(default)]
    pub tile_revision: u64,
    /// A destroyed solid requests the source global water/lava drainage pass.
    #[serde(default)]
    pub fluid_dirty: bool,
    /// The SourceClassic global roomPath grid, regenerated by campaign and
    /// custom-room initialization. Historical snapshots may omit it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source_room_path: Option<[[u8; 4]; 5]>,
    /// Generation-time switch for source Create projections. This is derived
    /// from the campaign revision and intentionally never enters snapshots.
    #[serde(skip)]
    pub(crate) source_create_projection: bool,
}

pub(crate) enum TileMaskScope {
    All,
    Active,
    ActiveCompleteRows,
}

#[derive(Clone, Copy)]
enum MaskProbe {
    Point(Vec2, CollisionPrecision),
    AxisLine(Vec2, Vec2, CollisionPrecision),
    InclusiveRect(Vec2, Vec2, CollisionPrecision),
    Area(Rect, CollisionPrecision),
}

impl MaskProbe {
    fn hits(self, mask: &crate::catalog::CollisionMask) -> bool {
        match self {
            Self::Area(r, precision) => mask.intersects(r, precision),
            Self::Point(p, precision) => mask.contains(p, precision),
            Self::AxisLine(a, b, precision) => mask.intersects_axis_line(a, b, precision),
            Self::InclusiveRect(a, b, precision) => mask.intersects_rectangle(a, b, precision),
        }
    }

    fn tiles(self, world: &World, family: &str, scope: TileMaskScope) -> bool {
        let bounds = match self {
            Self::Area(r, _) => r,
            Self::Point(p, _) => Rect::new(p.x, p.y, 0.001, 0.001),
            Self::AxisLine(a, b, _) => {
                let Some(rect) = Rect::axis_line_bounds(a, b) else {
                    return false;
                };
                rect
            }
            Self::InclusiveRect(a, b, _) => {
                // Clamp only the broad phase to the signed bounds of source tile masks.
                // Keep both original endpoints for the raw-inclusive pixel comparison.
                let axis = |x: f64| x.clamp(i32::MIN as f64, i32::MAX as f64);
                Rect::new(
                    axis(a.x.min(b.x)),
                    axis(a.y.min(b.y)),
                    (axis(a.x) - axis(b.x)).abs() + 1.0,
                    (axis(a.y) - axis(b.y)).abs() + 1.0,
                )
            }
        };
        world.any_tile_mask(bounds, family, scope, |_, mask| self.hits(mask))
    }

    fn active_family(self, world: &World, family: &str, excluded: Option<u64>) -> bool {
        self.tiles(world, family, TileMaskScope::Active)
            || world
                .active_family_entities(family, excluded)
                .any(|entity| self.hits(&entity.collision_mask()))
    }
}

impl World {
    pub(crate) fn is_level_room(&self) -> bool {
        match self.name.as_str() {
            "rTutorial" | "rLoadLevel" | "rLevel" | "rLevel2" | "rLevel3" | "rOlmec" => true,
            room if room.starts_with('r') => false,
            _ => (1..=16).contains(&self.level),
        }
    }

    pub fn new(width: usize, height: usize, area: Area, level: u32) -> Self {
        Self {
            width,
            height,
            tiles: vec![Tile::default(); width * height],
            entities: Vec::new(),
            generated_graphic_tiles: Vec::new(),
            generated_graphic_serial: 0,
            entrance: Vec2::new(40.0, 40.0),
            exit: Vec2::new(616.0, 504.0),
            area,
            level,
            dark: false,
            name: String::new(),
            next_id: 1,
            creation_serial: 0,
            tile_revision: 0,
            fluid_dirty: false,
            source_room_path: None,
            source_create_projection: false,
        }
    }
    /// Append in source emission order. Only the independent graphics counter
    /// advances: no actor reservation/Create, terrain replacement, RNG or event.
    pub fn add_generated_graphic_tile(
        &mut self,
        graphic: GeneratedGraphicTileSpec,
    ) -> Result<GeneratedGraphicTileHandle, GraphicTileAllocationError> {
        let next = self
            .generated_graphic_serial
            .checked_add(1)
            .ok_or(GraphicTileAllocationError::HandleExhausted)?;
        let handle = GeneratedGraphicTileHandle(next);
        self.generated_graphic_tiles
            .push(GeneratedGraphicTile { handle, graphic });
        self.generated_graphic_serial = next;
        Ok(handle)
    }

    pub fn generated_graphic_tile(
        &self,
        handle: GeneratedGraphicTileHandle,
    ) -> Option<&GeneratedGraphicTile> {
        self.generated_graphic_tiles
            .iter()
            .find(|tile| tile.handle == handle)
    }

    /// Physical graphics removal only; it never dispatches actor Destroy.
    pub fn remove_generated_graphic_tile(&mut self, handle: GeneratedGraphicTileHandle) -> bool {
        let before = self.generated_graphic_tiles.len();
        self.generated_graphic_tiles
            .retain(|tile| tile.handle != handle);
        before != self.generated_graphic_tiles.len()
    }

    /// Exact source depth equality, including equal signed zero. Remaining
    /// records retain their current order; the host graphics counter persists.
    pub fn remove_generated_graphics_at_depth(&mut self, depth: f64) -> usize {
        let before = self.generated_graphic_tiles.len();
        self.generated_graphic_tiles
            .retain(|tile| tile.graphic.depth != depth);
        before - self.generated_graphic_tiles.len()
    }

    pub(crate) fn tile_origin(&self, index: usize) -> Vec2 {
        Vec2::new(
            (index % self.width) as f64 * TILE_SIZE,
            (index / self.width) as f64 * TILE_SIZE,
        )
    }

    pub(crate) fn tile_mask_at_index(&self, index: usize) -> crate::catalog::CollisionMask {
        self.tile_collision_mask((index % self.width) as i32, (index / self.width) as i32)
    }

    pub(crate) fn tile_bounds_at_index(&self, index: usize) -> Rect {
        self.tile_mask_at_index(index).bounds()
    }

    pub fn tile(&self, x: i32, y: i32) -> Option<&Tile> {
        if x < 0 || y < 0 || x as usize >= self.width || y as usize >= self.height {
            None
        } else {
            self.tiles.get(y as usize * self.width + x as usize)
        }
    }
    pub fn set_tile(&mut self, x: usize, y: usize, object: impl Into<String>) {
        if x < self.width && y < self.height {
            self.creation_serial = self.creation_serial.saturating_add(1);
            self.tile_revision = self.tile_revision.wrapping_add(1);
            let mut replacement = Tile::new(object);
            replacement.creation_serial = self.creation_serial;
            let previous = &self.tiles[y * self.width + x];
            if previous.object != replacement.object
                && crate::catalog::is_a(&previous.object, "oSolid")
            {
                self.fluid_dirty = true;
            }
            self.tiles[y * self.width + x] = replacement;
        }
    }

    pub fn set_tile_row(
        &mut self,
        columns: impl IntoIterator<Item = usize>,
        y: usize,
        object: &str,
    ) {
        for x in columns {
            self.set_tile(x, y, object);
        }
    }

    /// Collision mask of the instance stored at this tile origin. Tiles retain
    /// source origins and sprite footprints; a storage cell is not a collider.
    /// An explicit terrain sprite corresponds to source `sprite_index` writes
    /// (notably the otherwise sprite-less oSolid shop ice blocks).
    pub fn tile_bounds(&self, x: i32, y: i32) -> Rect {
        self.tile_collision_mask(x, y).bounds()
    }

    /// First live terrain metadata slot using floor-to-`usize` cell coordinates.
    pub(crate) fn terrain_metadata_index_in_cell(&self, x: usize, y: usize) -> Option<usize> {
        self.entities
            .iter()
            .position(|entity| entity.is_live_terrain_metadata_in_cell(x, y))
    }

    pub(crate) fn terrain_metadata_in_cell(&self, x: f64, y: f64) -> Option<&Entity> {
        self.live_named("oTerrainMetadata").find(|entity| {
            (entity.pos.x / TILE_SIZE).floor() == x && (entity.pos.y / TILE_SIZE).floor() == y
        })
    }

    pub(crate) fn terrain_metadata_at_center(&self, center: Vec2) -> Option<&Entity> {
        self.live_named("oTerrainMetadata")
            .find(|entity| entity.pos == center)
    }

    /// Property writes match the exact center. Terrain Create can also claim
    /// an off-center proxy and move it to the center.
    pub(crate) fn ensure_terrain_metadata(&mut self, center: Vec2) -> &mut Entity {
        if let Some(metadata) = self.terrain_metadata_at_center(center) {
            let id = metadata.id;
            return self.entity_mut(id).unwrap();
        }
        self.spawn_hidden_terrain_metadata(center)
    }

    /// Exact metadata allocation supplying a tile's explicit sprite/frame.
    /// A preferred Source binding excludes coordinate aliases. With no binding,
    /// the first live coordinate provider with terrain_sprite retains authority.
    pub(crate) fn tile_sprite_metadata(&self, x: i32, y: i32) -> Option<&Entity> {
        let tile = self.tile(x, y)?;
        self.live_named("oTerrainMetadata").find(|metadata| {
            tile.source_metadata_id.is_none_or(|id| metadata.id == id)
                && (metadata.pos.x / TILE_SIZE).floor() as i32 == x
                && (metadata.pos.y / TILE_SIZE).floor() as i32 == y
                && metadata.text.contains_key("terrain_sprite")
        })
    }

    pub fn tile_collision_mask(&self, x: i32, y: i32) -> crate::catalog::CollisionMask {
        let origin = Vec2::new(f64::from(x) * TILE_SIZE, f64::from(y) * TILE_SIZE);
        let Some(tile) = self.tile(x, y) else {
            return crate::catalog::instance_mask("", "", origin, 0.0, Vec2::new(1.0, 1.0), 0.0);
        };
        let sprite = self.tile_sprite_metadata(x, y).and_then(|metadata| {
            metadata
                .text
                .get("terrain_sprite")
                .map(|sprite| (sprite.as_str(), metadata.animation))
        });
        tile.collision_mask(origin, sprite)
    }

    /// Source group query against stored tile instances. It inspects complete
    /// masks, including portions extending beyond their storage cells. Dynamic
    /// instances are handled separately by callers that need them.
    pub fn tiles_collide(&self, r: Rect, group: &str) -> bool {
        self.tiles_collide_precision(r, group, CollisionPrecision::BoundingBox)
    }

    pub fn tiles_collide_precision(
        &self,
        r: Rect,
        group: &str,
        precision: CollisionPrecision,
    ) -> bool {
        MaskProbe::Area(r, precision).tiles(self, group, TileMaskScope::All)
    }

    /// Source collision_rectangle query over active stored family members.
    pub(crate) fn tiles_collide_active_precision(
        &self,
        r: Rect,
        group: &str,
        precision: CollisionPrecision,
    ) -> bool {
        MaskProbe::Area(r, precision).tiles(self, group, TileMaskScope::Active)
    }

    /// Explicit source collision_rectangle over active stored family members.
    /// Corners remain raw inclusive arguments; held targets stay eligible.
    /// The optional exclusion denotes a dynamic caller, never a numeric sentinel.
    /// This is a geometric hit predicate; signed native handle truth is separate.
    pub fn rectangle_family_except(
        &self,
        first: Vec2,
        second: Vec2,
        family: &str,
        excluded: Option<u64>,
        precision: CollisionPrecision,
    ) -> bool {
        MaskProbe::InclusiveRect(first, second, precision).active_family(self, family, excluded)
    }

    pub(crate) fn active_family_entities<'a>(
        &'a self,
        family: &'a str,
        excluded: Option<u64>,
    ) -> impl Iterator<Item = &'a Entity> + Clone {
        self.entities
            .iter()
            .filter(move |entity| Some(entity.id) != excluded && entity.is_active_member_of(family))
    }

    pub(crate) fn active_family_entities_mut(
        &mut self,
        family: &str,
    ) -> impl Iterator<Item = &mut Entity> {
        self.entities
            .iter_mut()
            .filter(move |entity| entity.is_active_member_of(family))
    }

    /// Explicit source axis-aligned collision_line query over tile instances.
    pub fn tiles_line_precision(
        &self,
        first: Vec2,
        second: Vec2,
        group: &str,
        precision: CollisionPrecision,
    ) -> bool {
        MaskProbe::AxisLine(first, second, precision).tiles(self, group, TileMaskScope::All)
    }

    /// Source collision_line query over active stored family members.
    pub(crate) fn tiles_line_active_precision(
        &self,
        first: Vec2,
        second: Vec2,
        group: &str,
        precision: CollisionPrecision,
    ) -> bool {
        MaskProbe::AxisLine(first, second, precision).tiles(self, group, TileMaskScope::Active)
    }

    /// Source collision_line(..., oSolid, true, true) for axis-aligned script
    /// probes. Explicit family queries include held solids and skip inactive
    /// instances; the engine solid flag does not select the queried family.
    /// Callers round each complete source endpoint expression before querying.
    pub fn solid_line_except(&self, first: Vec2, second: Vec2, excluded: u64) -> bool {
        self.line_family_except(first, second, "oSolid", Some(excluded))
    }

    pub(crate) fn line_family_except(
        &self,
        first: Vec2,
        second: Vec2,
        family: &str,
        excluded: Option<u64>,
    ) -> bool {
        MaskProbe::AxisLine(first, second, CollisionPrecision::Precise)
            .active_family(self, family, excluded)
    }

    /// Source instance-place overlap against an active object family. Unlike
    /// an edge/rectangle probe, this compares the caller's complete translated
    /// sprite mask with each candidate instance mask.
    pub(crate) fn mask_intersects_active_family_except(
        &self,
        mask: &crate::catalog::CollisionMask,
        family: &str,
        excluded: Option<u64>,
    ) -> bool {
        let bounds = mask.bounds();
        if !bounds.is_valid() {
            return false;
        }
        self.active_family_entities(family, excluded)
            .any(|entity| mask.intersects_mask(&entity.collision_mask()))
            || self.any_tile_mask(
                bounds,
                family,
                TileMaskScope::ActiveCompleteRows,
                |_, tile| mask.intersects_mask(tile),
            )
    }

    /// Point form of the same tile-instance mask query, with exact half-open
    /// containment rather than a tiny rectangle that can touch a nearby edge.
    pub fn tiles_point(&self, point: Vec2, group: &str) -> bool {
        self.tiles_point_precision(point, group, CollisionPrecision::BoundingBox)
    }

    pub fn tiles_point_precision(
        &self,
        point: Vec2,
        group: &str,
        precision: CollisionPrecision,
    ) -> bool {
        MaskProbe::Point(point, precision).tiles(self, group, TileMaskScope::All)
    }

    /// Source `collision_point(x, y, family, 0, 0)` across stored tile and
    /// dynamic family instances. Inactive, destroyed, and non-family members
    /// are excluded; held state and the engine `solid` flag are irrelevant.
    pub fn point_family_active(&self, point: Vec2, family: &str) -> bool {
        MaskProbe::Point(point, CollisionPrecision::BoundingBox).active_family(self, family, None)
    }

    pub(crate) fn any_tile_mask(
        &self,
        bounds: Rect,
        group: &str,
        scope: TileMaskScope,
        matches: impl Fn(usize, &crate::catalog::CollisionMask) -> bool,
    ) -> bool {
        if !bounds.is_valid() || self.width == 0 {
            return false;
        }
        let tile_eligible = |tile: &Tile| {
            (matches!(scope, TileMaskScope::All) || tile.engine_active)
                && crate::catalog::is_a(&tile.object, group)
        };
        let candidate_origins = |mask: Rect| {
            let x0 = ((bounds.x - mask.x - mask.w) / TILE_SIZE).floor() as i32;
            let y0 = ((bounds.y - mask.y - mask.h) / TILE_SIZE).floor() as i32;
            let x1 = ((bounds.x + bounds.w - mask.x) / TILE_SIZE).floor() as i32;
            let y1 = ((bounds.y + bounds.h - mask.y) / TILE_SIZE).floor() as i32;
            (x0, y0, x1, y1)
        };
        let (x0, y0, x1, y1) = candidate_origins(crate::catalog::all_sprite_bounds());
        let cell_in_range = |position: f64, min, max| {
            let cell = position / TILE_SIZE;
            if cell < 0.0 {
                return None;
            }
            let index = cell as i32;
            (min..=max).contains(&index).then_some(index)
        };
        let mut overridden = bit_vec::BitVec::from_elem(self.tiles.len(), false);
        let mut sprite_masks = self.live_named("oTerrainMetadata").filter_map(|metadata| {
            let y = cell_in_range(metadata.pos.y, y0, y1)?;
            let x = cell_in_range(metadata.pos.x, x0, x1)?;
            let sprite = metadata.text.get("terrain_sprite")?;
            let tile = self.tile(x, y)?;
            let index = y as usize * self.width + x as usize;
            if overridden[index] || tile.source_metadata_id.is_some_and(|id| id != metadata.id) {
                return None;
            }
            // The first sprite provider owns its cell even if its mask misses.
            overridden.set(index, true);
            let origin = Vec2::new(f64::from(x) * TILE_SIZE, f64::from(y) * TILE_SIZE);
            let envelope = crate::catalog::sprite_mask_envelope(&tile.object, sprite, origin);
            if !envelope.intersects(bounds) || !tile_eligible(tile) {
                return None;
            }
            let mask = tile.collision_mask(origin, Some((sprite, metadata.animation)));
            Some((index, mask))
        });
        if sprite_masks.any(|(index, mask)| matches(index, &mask)) {
            return true;
        }

        let rows = match scope {
            TileMaskScope::ActiveCompleteRows => self.tiles.len() / self.width,
            _ => self.height,
        };
        let envelope = crate::catalog::group_bounds(group).unwrap_or(Rect::new(0.0, 0.0, 0.0, 0.0));
        let (x0, y0, x1, y1) = candidate_origins(envelope);
        let last_column = (self.width as i32).saturating_sub(1);
        let last_row = (rows as i32).saturating_sub(1);
        for y in y0.max(0)..=y1.min(last_row) {
            for x in x0.max(0)..=x1.min(last_column) {
                let index = y as usize * self.width + x as usize;
                let Some(tile) = self.tile(x, y) else {
                    return false;
                };
                if !overridden[index]
                    && tile_eligible(tile)
                    && matches(index, &tile.collision_mask(self.tile_origin(index), None))
                {
                    return true;
                }
            }
        }
        false
    }
    pub fn solid_at(&self, x: f64, y: f64) -> bool {
        self.solid_at_except(x, y, 0)
    }
    pub fn solid_point_except(&self, pos: Vec2, excluded: u64) -> bool {
        self.solid_at_except(pos.x, pos.y, excluded)
    }
    pub(crate) fn active_solid_at(&self, point: Vec2) -> bool {
        self.solid_point_active(point, CollisionPrecision::BoundingBox, None)
    }

    /// Explicit source `collision_point(x, y, oSolid, prec, notme)` query.
    ///
    /// `precision` selects the source collision mask mode. `excluded_caller`
    /// models `notme`: `None` leaves the caller eligible, while `Some(id)`
    /// ignores that dynamic instance. Only active `oSolid` family instances
    /// participate; held state and GameMaker's independent object `solid`
    /// property do not affect explicit family membership.
    pub fn solid_point_active(
        &self,
        point: Vec2,
        precision: CollisionPrecision,
        excluded_caller: Option<u64>,
    ) -> bool {
        point.x.is_finite()
            && point.y.is_finite()
            && MaskProbe::Point(point, precision).active_family(self, "oSolid", excluded_caller)
    }
    /// Legacy BBox occupancy query retained for existing callers. Source
    /// collision_point adapters should use `solid_point_active` and provide
    /// their explicit precision and caller-exclusion semantics.
    pub fn solid_at_except(&self, x: f64, y: f64, excluded: u64) -> bool {
        if !x.is_finite() || !y.is_finite() {
            return false;
        }
        let point = Vec2::new(x, y);
        self.tiles_point(point, "oSolid")
            || self
                .unheld_solids(excluded)
                .any(|entity| entity.mask_contains(point, CollisionPrecision::BoundingBox))
    }
    /// Tile-only rectangle query. Use collides_except for dynamic solids too.
    pub fn collides(&self, r: Rect) -> bool {
        self.tiles_collide(r, "oSolid")
    }
    pub fn collides_except(&self, r: Rect, excluded: u64) -> bool {
        self.collides(r)
            || self
                .unheld_solids(excluded)
                .any(|entity| entity.sprite_bounds().intersects(r))
    }

    fn unheld_solids(&self, excluded: u64) -> impl Iterator<Item = &Entity> {
        self.entities
            .iter()
            .filter(move |e| e.id != excluded && e.alive && e.solid && !e.held)
    }

    pub fn spawn(&mut self, object: impl Into<String>, pos: Vec2) -> u64 {
        self.spawn_mut(object, pos).id
    }

    pub(crate) fn spawn_mut(&mut self, object: impl Into<String>, pos: Vec2) -> &mut Entity {
        let slot = self.spawn_slot(object, pos);
        &mut self.entities[slot]
    }

    /// Run local Create before the level generator applies its overrides.
    pub(crate) fn spawn_generated(&mut self, rng: &mut Rng, name: &str, pos: Vec2) -> &mut Entity {
        crate::creation::GeneratedCreate::Plain.spawn(self, rng, name, pos)
    }

    /// A reused ID keeps its first live receiver. Nested spawns only append.
    pub(crate) fn spawn_slot(&mut self, object: impl Into<String>, pos: Vec2) -> usize {
        let id = self.next_id;
        self.next_id += 1;
        let mut e = Entity::new(id, object, pos);
        self.creation_serial = self.creation_serial.saturating_add(1);
        e.creation_serial = self.creation_serial;
        crate::enemies::init_entity(&mut e);
        crate::items::init_entity(&mut e);
        crate::world_events::init_entity(&mut e);
        crate::traps::init_entity(&mut e);
        let slot = self.live_entity_index(id).unwrap_or(self.entities.len());
        self.entities.push(e);
        crate::enemies::on_spawn(self, slot);
        slot
    }

    pub(crate) fn spawn_hidden_terrain_metadata(&mut self, center: Vec2) -> &mut Entity {
        let metadata = self.spawn_mut("oTerrainMetadata", center);
        metadata.sprite.clear();
        metadata
    }
    pub fn entity(&self, id: u64) -> Option<&Entity> {
        self.entities.iter().find(|e| e.id == id && e.alive)
    }
    pub fn entity_mut(&mut self, id: u64) -> Option<&mut Entity> {
        self.entities.iter_mut().find(|e| e.id == id && e.alive)
    }

    pub(crate) fn stored_named(&self, name: &str) -> impl DoubleEndedIterator<Item = &Entity> {
        self.entities
            .iter()
            .filter(move |actor| actor.object == name)
    }

    pub(crate) fn live_named(&self, name: &str) -> impl DoubleEndedIterator<Item = &Entity> {
        self.stored_named(name).filter(|actor| actor.alive)
    }

    pub(crate) fn active_named(&self, name: &str) -> impl Iterator<Item = &Entity> {
        self.live_named(name).filter(|actor| actor.engine_active)
    }

    pub(crate) fn first_stored(&self, name: &str) -> Option<&Entity> {
        self.stored_named(name).next()
    }

    pub(crate) fn first_live(&self, name: &str) -> Option<&Entity> {
        self.live_named(name).next()
    }

    pub(crate) fn first_stored_mut(&mut self, name: &str) -> Option<&mut Entity> {
        self.entities.iter_mut().find(|actor| actor.object == name)
    }

    pub(crate) fn first_live_mut(&mut self, name: &str) -> Option<&mut Entity> {
        self.entities
            .iter_mut()
            .find(|actor| actor.alive && actor.object == name)
    }

    pub(crate) fn has_stored(&self, name: &str) -> bool {
        self.first_stored(name).is_some()
    }

    pub(crate) fn has_live(&self, name: &str) -> bool {
        self.first_live(name).is_some()
    }

    pub(crate) fn has_active(&self, name: &str) -> bool {
        self.active_named(name).next().is_some()
    }

    pub(crate) fn has_active_family(&self, family: &str) -> bool {
        self.active_family_entities(family, None).next().is_some()
    }

    /// Read the first local record, including one retired by a nested callback.
    /// The dispatcher handles actors partitioned into hidden storage.
    pub(crate) fn stored_entity(&self, id: u64) -> Option<&Entity> {
        self.entities.iter().find(|entity| entity.id == id)
    }

    /// Match both keys during selection. An earlier duplicate may have another object.
    pub(crate) fn stored_object(&self, id: u64, object: &str) -> Option<&Entity> {
        self.entities
            .iter()
            .find(|entity| entity.id == id && entity.object == object)
    }

    pub(crate) fn stored_object_mut(&mut self, id: u64, object: &str) -> Option<&mut Entity> {
        self.entities
            .iter_mut()
            .find(|entity| entity.id == id && entity.object == object)
    }

    pub(crate) fn stored_entity_mut(&mut self, id: u64) -> Option<&mut Entity> {
        self.entities.iter_mut().find(|entity| entity.id == id)
    }

    pub(crate) fn live_entity_index(&self, id: u64) -> Option<usize> {
        self.entities
            .iter()
            .position(|entity| entity.id == id && entity.alive)
    }

    pub(crate) fn stored_entity_index(&self, id: u64) -> Option<usize> {
        self.entities.iter().position(|entity| entity.id == id)
    }

    /// In-place callbacks read the first live receiver and write the first stored slot.
    pub(crate) fn live_receiver_slot(&mut self, id: u64) -> Option<usize> {
        let slot = self.stored_entity_index(id)?;
        if !self.entities[slot].alive {
            self.entities[slot] = self.entity(id)?.clone();
        }
        Some(slot)
    }

    /// Freeze this pass's recipients in physical order before callbacks can spawn or retire actors.
    pub(crate) fn snapshot_entity_ids(&self, mut select: impl FnMut(&Entity) -> bool) -> Vec<u64> {
        self.entities
            .iter()
            .filter(|entity| select(entity))
            .map(|entity| entity.id)
            .collect()
    }

    /// Write back to the receiver's first stored slot, even if retired.
    pub(crate) fn publish_receiver(&mut self, receiver: Entity) -> u64 {
        let id = receiver.id;
        if let Some(slot) = self.stored_entity_mut(id) {
            *slot = receiver;
        }
        id
    }
}

/// Algorithm identity is explicit for canonical state and versioned replays.
/// Missing historical serialized identity means LegacySplitMix64V1, regardless
/// of the algorithm selected by a new-game constructor.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum RngAlgorithm {
    #[serde(rename = "legacy_splitmix64_v1")]
    LegacySplitMix64V1,
    #[serde(rename = "gm8_lcg32_v1")]
    Gm8Lcg32V1,
}

impl RngAlgorithm {
    fn historical_wire_default() -> Self {
        Self::LegacySplitMix64V1
    }
}

#[derive(Debug, Clone, Copy)]
enum RngState {
    Legacy(u64),
    Canonical(u32),
}

#[derive(Debug, Clone)]
pub struct Rng {
    state: RngState,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
#[error("Canonical seed {seed} exceeds {}", u32::MAX)]
pub struct RngSeedError {
    pub seed: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum SourceRandError {
    #[error("Signed source rand requires the canonical RNG")]
    RequiresCanonicalAlgorithm,
    #[error("Source rand width {0} exceeds the exact supported domain")]
    UnsupportedWidth(i64),
}

impl Serialize for Rng {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        use serde::ser::SerializeStruct;
        match self.state {
            RngState::Legacy(state) => {
                // Preserve historical Game serialization bytes and state hashes.
                // Legacy identity is unambiguous for this old wire shape.
                let mut wire = serializer.serialize_struct("Rng", 1)?;
                wire.serialize_field("state", &state)?;
                wire.end()
            }
            RngState::Canonical(state) => {
                let mut wire = serializer.serialize_struct("Rng", 2)?;
                wire.serialize_field("algorithm", &RngAlgorithm::Gm8Lcg32V1)?;
                wire.serialize_field("state", &state)?;
                wire.end()
            }
        }
    }
}
// Compatibility covers the observed JSON-object save/replay contract. The
// historical derived struct's sequence/binary forms are not a versioned public
// wire format here; this adapter does not claim to preserve those forms.
impl<'de> Deserialize<'de> for Rng {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        #[derive(Deserialize)]
        struct Wire {
            #[serde(default = "RngAlgorithm::historical_wire_default")]
            algorithm: RngAlgorithm,
            state: u64,
        }
        let wire = Wire::deserialize(deserializer)?;
        match wire.algorithm {
            RngAlgorithm::LegacySplitMix64V1 => Ok(Self::legacy(wire.state)),
            RngAlgorithm::Gm8Lcg32V1 => {
                Self::try_canonical(wire.state).map_err(serde::de::Error::custom)
            }
        }
    }
}

impl Rng {
    /// New runs use canonical raw u32 seeds. External u64 inputs use
    /// try_canonical(); historical state/replays use legacy() explicitly.
    pub fn new(seed: u32) -> Self {
        Self::new_canonical(seed)
    }
    pub fn legacy(seed: u64) -> Self {
        Self {
            state: RngState::Legacy(seed),
        }
    }
    pub fn new_canonical(seed: u32) -> Self {
        Self {
            state: RngState::Canonical(seed),
        }
    }
    /// External canonical seed input is checked, never silently narrowed.
    pub fn try_canonical(seed: u64) -> Result<Self, RngSeedError> {
        u32::try_from(seed)
            .map(Self::new_canonical)
            .map_err(|_| RngSeedError { seed })
    }
    pub fn algorithm(&self) -> RngAlgorithm {
        match self.state {
            RngState::Legacy(_) => RngAlgorithm::LegacySplitMix64V1,
            RngState::Canonical(_) => RngAlgorithm::Gm8Lcg32V1,
        }
    }
    /// Current state bits, with no draw. Canonical state occupies the low32 bits.
    pub fn state_bits(&self) -> u64 {
        match self.state {
            RngState::Legacy(state) => state,
            RngState::Canonical(state) => u64::from(state),
        }
    }
    /// One diagnostic raw draw. Canonical returns one new u32 state widened to
    /// u64; it does not combine two draws. This is not a GML random wrapper.
    pub fn next_u64(&mut self) -> u64 {
        match &mut self.state {
            RngState::Legacy(state) => {
                *state = state.wrapping_add(0x9e3779b97f4a7c15);
                let mut z = *state;
                z = (z ^ (z >> 30)).wrapping_mul(0xbf58476d1ce4e5b9);
                z = (z ^ (z >> 27)).wrapping_mul(0x94d049bb133111eb);
                z ^ (z >> 31)
            }
            RngState::Canonical(state) => {
                *state = state.wrapping_mul(0x08088405).wrapping_add(1);
                u64::from(*state)
            }
        }
    }
    /// Canonical selection uses unsigned multiply-high and always draws,
    /// including upper0. It equals source floor(random(upper)) for integer
    /// widths <=2^21. For larger widths this is the integer-core contract;
    /// arbitrary real-wrapper rounding is not claimed. Legacy keeps modulo
    /// selection and its historical no-draw upper0 behavior.
    pub fn range(&mut self, upper: u32) -> u32 {
        match self.algorithm() {
            RngAlgorithm::LegacySplitMix64V1 if upper == 0 => 0,
            RngAlgorithm::LegacySplitMix64V1 => (self.next_u64() % u64::from(upper)) as u32,
            RngAlgorithm::Gm8Lcg32V1 => ((self.next_u64() * u64::from(upper)) >> 32) as u32,
        }
    }
    pub(crate) fn point_in(&mut self, origin: Vec2, width: u32, height: u32) -> Vec2 {
        origin.offset(f64::from(self.range(width)), f64::from(self.range(height)))
    }

    pub(crate) fn scatter_axis(&mut self, origin: f64, spread: u32) -> f64 {
        origin + f64::from(self.range(spread)) - f64::from(self.range(spread))
    }

    pub(crate) fn scatter(&mut self, center: Vec2, spread: u32) -> Vec2 {
        Vec2::new(
            self.scatter_axis(center.x, spread),
            self.scatter_axis(center.y, spread),
        )
    }
    /// Exact finite-integer subset of source floor(random(max-min+1))+min.
    /// Both endpoints are i32; signed width magnitude must be <=2^21. This
    /// includes zero and negative widths, each consuming exactly one draw.
    /// Unsupported calls return an error before drawing rather than inventing
    /// endpoint swapping, clamping, or arbitrary x87 floating semantics.
    pub fn source_rand(&mut self, min: i32, max: i32) -> Result<i64, SourceRandError> {
        if self.algorithm() != RngAlgorithm::Gm8Lcg32V1 {
            return Err(SourceRandError::RequiresCanonicalAlgorithm);
        }
        let width = i64::from(max) - i64::from(min) + 1;
        if width.abs() > (1_i64 << 21) {
            return Err(SourceRandError::UnsupportedWidth(width));
        }
        let state = self.next_u64() as i64;
        Ok((state * width).div_euclid(1_i64 << 32) + i64::from(min))
    }
    pub fn chance(&mut self, numerator: u32, denominator: u32) -> bool {
        self.range(denominator) < numerator
    }
    pub(crate) fn first_successful_roll<T: Copy>(&mut self, choices: &[(T, u32)]) -> Option<T> {
        choices
            .iter()
            .find_map(|&(choice, one_in)| self.chance(1, one_in).then_some(choice))
    }
    pub fn unit(&mut self) -> f64 {
        match self.algorithm() {
            RngAlgorithm::LegacySplitMix64V1 => {
                (self.next_u64() >> 11) as f64 / (1_u64 << 53) as f64
            }
            RngAlgorithm::Gm8Lcg32V1 => self.next_u64() as f64 * (1.0 / 4294967296.0),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum GameEvent {
    Sound {
        name: String,
        pos: Vec2,
    },
    /// Source SS_IsSoundPlaying gate: the audio host starts this clip only
    /// after its previous playback has finished.
    SoundIfIdle {
        name: String,
        pos: Vec2,
    },
    /// Stop the named effect resource, including playback waiting for decode.
    SoundStop {
        name: String,
    },
    /// Persistent source resource pan; ordinary play calls retain this setting.
    SoundPan {
        name: String,
        pan: f32,
    },
    MusicPlay {
        name: String,
        looping: bool,
        if_idle: bool,
    },
    MusicStopAll,
    /// Source music frequency in Hz. This never changes the simulation clock.
    MusicFrequency {
        name: String,
        hz: u32,
    },
    Damage {
        amount: i32,
    },
    Collected {
        object: String,
        value: u32,
    },
    Explosion {
        pos: Vec2,
        radius: f64,
    },
    Message(String),
    Dialogue(SourceMessage),
    /// Classic clears both global message strings in oTransition Create.
    ClearSourceDialogue,
    LevelComplete,
    Died,
    Won,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum SourceMusicCommand {
    Play {
        name: String,
        looping: bool,
        if_idle: bool,
    },
    StopAll,
    Frequency {
        name: String,
        hz: i64,
    },
}

#[derive(Debug, Clone, Serialize, Deserialize, better_default::Default)]
pub struct SourceMusicState {
    #[default(true)]
    pub enabled: bool,
    #[serde(default)]
    pub frequencies: BTreeMap<String, i64>,
    #[serde(skip)]
    pub pending: Vec<SourceMusicCommand>,
}
impl SourceMusicState {
    pub fn frequency(&self, name: &str) -> i64 {
        self.frequencies.get(name).copied().unwrap_or(44_100)
    }
    pub fn take_commands(&mut self) -> Vec<SourceMusicCommand> {
        std::mem::take(&mut self.pending)
    }
    /// Drain the old Game before carrying these globals into a replacement.
    pub fn session_state(&self) -> Self {
        Self {
            enabled: self.enabled,
            frequencies: self.frequencies.clone(),
            pending: Vec::new(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SourceMessage {
    pub first: String,
    pub second: String,
    pub ticks: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum RunState {
    Playing,
    Dead,
    Transition,
    Ending,
    Won,
}

/// Generation behavior is independent of RNG identity. Missing historical
/// snapshots retain their original behavior, including old canonical snapshots.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum GenerationRevision {
    #[default]
    HistoricalV1,
    SourceClassicV2,
}

fn classic_down_to_run() -> bool {
    true
}

/// Source `view_object[0]`, independent of the followed actor's controller state.
#[derive(Debug, Default, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum ViewTarget {
    #[default]
    Player,
    Object(String),
    None,
}

/// Previous source Draw samples used only to smooth selected visual effects
/// between fixed simulation ticks. This is deliberately omitted from replay
/// and save state.
#[derive(Debug, Clone, Default)]
pub struct RenderHistory {
    pub player_red_color: f64,
    pub web_alpha: BTreeMap<u64, f64>,
    /// Prior Draw angles for Arrows, which render their source `image_angle`.
    /// Keyed by room instance identity so reused numeric IDs start unsmoothed.
    pub arrow_rotation: BTreeMap<(u64, u64), f64>,
    /// Room tick associated with the previous angle sample.
    pub arrow_level_tick: u64,
    /// Frame sampled by Classic's source Draw callback before it advances the
    /// item's authoritative cimg. The render snapshot repeats this frame at
    /// any refresh rate until the next fixed source Draw.
    pub price_marker_frames: BTreeMap<(u64, u64), f64>,
    /// Tick at which these source Draw samples were recorded.
    pub price_marker_tick: Option<u64>,
}
impl RenderHistory {
    fn previous_frame(current: &Game) -> Self {
        let previous_draw = if current.flags.contains("render_discontinuity") {
            Some(current)
        } else {
            current.draw_view.as_deref().map(Game::presentation)
        };
        let game = previous_draw.unwrap_or(current);
        let mut history = Self {
            player_red_color: game.player.value("red_color"),
            arrow_level_tick: game.level_tick,
            ..Self::default()
        };
        for actor in game.entities_including_hidden() {
            match actor.object.as_str() {
                "oWeb" => {
                    let alpha = actor.value_or("image_alpha", 1.0);
                    history.web_alpha.insert(actor.id, alpha);
                }
                "oArrow" if previous_draw.is_some() => {
                    let identity = (actor.id, actor.creation_serial);
                    history
                        .arrow_rotation
                        .insert(identity, actor.value("rotation"));
                }
                _ => {}
            }
        }
        history
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Game {
    /// Persistent source globals plus an outbox that survives event clearing.
    #[serde(default)]
    pub source_music: SourceMusicState,
    /// Immutable state observed by the source Draw phase, before Animation.
    #[serde(skip)]
    pub draw_view: Option<Box<Game>>,
    /// Render-only source samples; never part of serialized simulation state.
    #[serde(skip)]
    pub render_history: RenderHistory,
    pub seed: u64,
    pub tick: u64,
    pub level_tick: u64,
    pub rules: RulesPreset,
    /// The current custom room's source `global.customLevelAuthor`, including
    /// metadata loaded from an unsaved editor playtest snapshot.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub custom_level_author: Option<String>,
    /// scrInit defaults downToRun to true; settings.cfg can disable it.
    #[serde(default = "classic_down_to_run")]
    pub down_to_run: bool,
    pub player: Player,
    pub world: World,
    pub rng: Rng,
    #[serde(default, skip_serializing_if = "is_default")]
    pub generation_revision: GenerationRevision,
    pub events: Vec<GameEvent>,
    pub state: RunState,
    /// Classic snapshots campaign counters inside the lethal player Step,
    /// before later collection/deposit logic runs in that same Step.
    #[serde(skip)]
    pub death_stats_snapshot: Option<DeathStatsSnapshot>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ending: Option<crate::ending::EndingState>,
    #[serde(default, skip_serializing_if = "is_default")]
    pub view_target: ViewTarget,
    pub camera: Vec2,
    pub previous_camera: Vec2,
    /// Original is omitted so historical snapshots and hashes remain unchanged.
    #[serde(default, skip_serializing_if = "crate::SimulationView::is_original")]
    pub simulation_view: crate::SimulationView,
    pub flags: BTreeSet<String>,
    pub data: BTreeMap<String, f64>,
    #[serde(default)]
    pub lifetime_stats: crate::statistics::LifetimeStats,
    #[serde(default)]
    pub dispatcher: crate::dispatcher::State,
    #[serde(default = "crate::dispatcher::unset_alarms")]
    pub alarms: [i32; 12],
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub opening: Option<crate::opening::OpeningState>,
    #[serde(default)]
    pub game_over: crate::progression::GameOverState,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DeathStatsSnapshot {
    pub money: u32,
    pub kills: u32,
    pub saves: u32,
}

pub use DeathStatsSnapshot as RunStats;

impl RunStats {
    pub fn capture(game: &Game) -> Self {
        let count = |key: &str| game.value(key).max(0.0) as u32;
        Self {
            money: game.player.money,
            kills: count("kills"),
            saves: count("damsels"),
        }
    }
}

impl Game {
    numeric_properties!(pub(crate) value_or);

    pub fn set_simulation_view_extent(
        &mut self,
        width: f64,
        height: f64,
    ) -> Result<(), crate::SimulationViewError> {
        self.simulation_view = crate::SimulationView::from_extent(width, height)?;
        Ok(())
    }
    /// Evaluate at each source callback; do not cache the interpolated Draw camera.
    pub fn simulation_view_rect(&self) -> Rect {
        let active_level = self.is_level()
            && self
                .ending
                .as_ref()
                .is_none_or(crate::ending::EndingState::is_live_exit);
        let policy = if active_level {
            self.simulation_view
        } else {
            crate::SimulationView::Original
        };
        policy.rect(
            self.camera,
            self.world.width as f64 * 16.0,
            self.world.height as f64 * 16.0,
        )
    }
    pub(crate) fn held_entity(&self) -> Option<&Entity> {
        self.world.entity(self.player.held?)
    }

    /// Detach the live actor while leaving its pickup type for the caller's release logic.
    pub(crate) fn release_held_entity(&mut self) -> Option<&mut Entity> {
        let item = self.world.entity_mut(self.player.held.take()?)?;
        item.held = false;
        Some(item)
    }

    pub(crate) fn entities_including_hidden(&self) -> impl Iterator<Item = &Entity> {
        self.world
            .entities
            .iter()
            .chain(self.dispatcher.hidden_entities())
    }

    pub fn presentation(&self) -> &Game {
        self.draw_view.as_deref().unwrap_or(self)
    }
    pub(crate) fn capture_render_history(&mut self) {
        self.render_history = RenderHistory::previous_frame(self);
        self.draw_view = None;
    }
    pub fn capture_draw_view(&mut self) {
        self.draw_view = None;
        let mut draw = Box::new(self.clone());
        if !self.flags.contains("render_discontinuity") {
            self.dispatcher
                .prepare_draw_interpolation(&mut draw.world.entities);
        }
        self.draw_view = Some(draw);
    }
    /// Create callbacks run synchronously before producer assignments.
    pub fn spawn(&mut self, object: impl Into<String>, pos: Vec2) -> u64 {
        let id = self.world.spawn(object, pos);
        crate::dispatcher::create(self, id);
        id
    }
    #[track_caller]
    pub(crate) fn spawn_mut(&mut self, object: &str, pos: Vec2) -> &mut Entity {
        let id = self.spawn(object, pos);
        self.world.entity_mut(id).unwrap()
    }
    pub fn is_level(&self) -> bool {
        const HUB_FLAGS: [&str; 6] = [
            "hub",
            "hub_title",
            "hub_scores",
            "hub_sun",
            "hub_moon",
            "hub_stars",
        ];
        if self.opening.is_some()
            || self
                .ending
                .as_ref()
                .is_some_and(|ending| ending.stage != crate::ending::EndingStage::Exit)
            || HUB_FLAGS.into_iter().any(|flag| self.flags.contains(flag))
        {
            return false;
        }
        self.is_tutorial() || self.is_load_level() || self.world.is_level_room()
    }
    fn is_tutorial(&self) -> bool {
        self.world.name == "rTutorial" || self.flags.contains("tutorial")
    }
    pub fn is_load_level(&self) -> bool {
        self.world.name == "rLoadLevel"
            || self.flags.contains("custom")
            || self.flags.contains("custom_level")
    }
    pub fn is_real_level(&self) -> bool {
        self.is_level() && !self.is_tutorial() && !self.is_load_level()
    }
    /// The oGame source clock starts at 1 on every room entry, then
    /// increments before simulation and wraps after 100,000,000.
    pub fn engine_time(&self) -> u64 {
        self.level_tick.wrapping_add(1) % 100_000_001
    }
    pub fn shell(seed: u32, rules: RulesPreset) -> Self {
        Self::shell_from_rng(u64::from(seed), rules, Rng::new(seed))
    }
    pub fn shell_with_music(seed: u32, rules: RulesPreset, music: SourceMusicState) -> Self {
        let mut game = Self::shell(seed, rules);
        game.source_music = music;
        game
    }

    /// Apply Classic's `global.graphicsHigh` switch. Its inverse flag is
    /// consumed by both generation callbacks and runtime visual-effect births.
    pub fn set_graphics_high(&mut self, enabled: bool) {
        if enabled {
            self.flags.remove("low_graphics");
        } else {
            self.flags.insert("low_graphics".into());
        }
    }
    pub fn try_shell(seed: u64, rules: RulesPreset) -> Result<Self, RngSeedError> {
        Ok(Self::shell_from_rng(seed, rules, Rng::try_canonical(seed)?))
    }
    pub fn legacy_shell(seed: u64, rules: RulesPreset) -> Self {
        Self::shell_from_rng(seed, rules, Rng::legacy(seed))
    }
    pub fn shell_with_algorithm(
        seed: u64,
        rules: RulesPreset,
        algorithm: RngAlgorithm,
    ) -> Result<Self, RngSeedError> {
        match algorithm {
            RngAlgorithm::Gm8Lcg32V1 => Self::try_shell(seed, rules),
            RngAlgorithm::LegacySplitMix64V1 => Ok(Self::legacy_shell(seed, rules)),
        }
    }
    fn shell_from_rng(seed: u64, rules: RulesPreset, rng: Rng) -> Self {
        let generation_revision = match rng.algorithm() {
            RngAlgorithm::LegacySplitMix64V1 => GenerationRevision::HistoricalV1,
            RngAlgorithm::Gm8Lcg32V1 => GenerationRevision::SourceClassicV2,
        };
        Self {
            draw_view: None,
            render_history: RenderHistory::default(),
            seed,
            tick: 0,
            level_tick: 0,
            rules,
            custom_level_author: None,
            down_to_run: true,
            source_music: SourceMusicState::default(),
            player: Player::default(),
            world: World::new(42, 34, Area::Mines, 1),
            rng,
            generation_revision,
            events: Vec::new(),
            state: RunState::Playing,
            death_stats_snapshot: None,
            ending: None,
            opening: None,
            game_over: Default::default(),
            lifetime_stats: Default::default(),
            dispatcher: Default::default(),
            alarms: crate::dispatcher::unset_alarms(),
            view_target: ViewTarget::Player,
            camera: Vec2::default(),
            previous_camera: Vec2::default(),
            simulation_view: crate::SimulationView::Original,
            flags: BTreeSet::new(),
            data: BTreeMap::new(),
        }
    }
    pub(crate) fn source_runtime_error(&mut self, detail: impl std::fmt::Display) {
        *self.data.entry("source_runtime_errors".into()).or_default() += 1.0;
        self.events.push(GameEvent::Message(format!(
            "SOURCE RUNTIME ERROR: {detail}"
        )));
    }

    pub fn sound(&mut self, name: impl Into<String>, pos: Vec2) {
        self.events.push(GameEvent::Sound {
            name: name.into(),
            pos,
        })
    }
    pub fn sound_if_idle(&mut self, name: impl Into<String>, pos: Vec2) {
        self.events.push(GameEvent::SoundIfIdle {
            name: name.into(),
            pos,
        });
    }
    pub fn stop_sound(&mut self, name: impl Into<String>) {
        self.events.push(GameEvent::SoundStop { name: name.into() });
    }
    pub fn set_sound_pan(&mut self, name: impl Into<String>, pan: f32) {
        self.events.push(GameEvent::SoundPan {
            name: name.into(),
            pan,
        });
    }
    pub fn set_music_frequency(&mut self, name: impl Into<String>, hz: u32) {
        let name = name.into();
        self.set_source_music_frequency(name, i64::from(hz));
    }
    pub fn set_source_music_frequency(&mut self, name: impl Into<String>, hz: i64) {
        let name = name.into();
        self.source_music.frequencies.insert(name.clone(), hz);
        crate::music::emit(self, SourceMusicCommand::Frequency { name, hz });
    }

    /// Callers handle invincibility and emit Damage at the source callback's
    /// own point relative to blood, item destruction and stun.
    pub(crate) fn apply_player_hit(
        &mut self,
        amount: i32,
        on_death: impl FnOnce(&mut crate::statistics::LifetimeStats),
    ) -> Option<GameEvent> {
        (self.player.health > 0.0).then(|| {
            self.player.lose_health(amount);
            if self.player.health <= 0.0 && self.is_real_level() {
                on_death(&mut self.lifetime_stats);
            }
            GameEvent::Damage { amount }
        })
    }

    pub fn damage_player(&mut self, amount: i32) {
        if !self.player.cheat_invulnerable
            && self.player.invincible == 0
            && let Some(damage) = self.apply_player_hit(amount, |_| {})
        {
            self.player.invincible = 60;
            self.player.stun = 20;
            self.events.push(damage);
            self.sound("sndHurt", self.player.pos);
        }
    }
}

#[cfg(test)]
mod storage_tests {
    use super::*;

    #[test]
    fn create_runs_once_for_missing_or_zero_markers_and_preserves_other_values() {
        let mut actor = Entity::new(1, "oLeaf", Vec2::default());
        assert!(actor.begin_create("parent"));
        assert!(!actor.begin_create("parent"));
        for value in [0.0, -0.0, 1.0, -1.0, f64::INFINITY, f64::NAN] {
            actor.set_value("child", value);
            assert_eq!(actor.begin_create("child"), value == 0.0);
            let expected = if value == 0.0 { 1.0 } else { value };
            assert_eq!(actor.value("child").to_bits(), expected.to_bits());
            assert!(!actor.begin_create("child"));
        }
    }

    #[test]
    fn nested_spawns_use_the_first_live_receiver_of_a_reused_id() {
        let mut world = World::new(8, 8, Area::Mines, 1);
        let id = world.next_id;
        let mut retired = Entity::new(id, "oBarrierEmitter", Vec2::default());
        retired.alive = false;
        let pos = Vec2::new(16.0, 32.0);
        world.entities = vec![retired, Entity::new(id, "oGiantSpiderHang", pos)];

        assert_eq!(world.spawn("oRock", Vec2::default()), id);
        assert_eq!(world.live_entity_index(id), Some(1));
        assert_eq!(world.stored_entity_index(id), Some(0));
        assert_eq!(world.entities[2].object, "oRock");
        assert!(!world.has_live("oBarrier"));
        let webs: Vec<_> = world.live_named("oWeb").map(|e| e.pos).collect();
        assert_eq!(webs, [pos.offset(0., 16.), pos.offset(16., 16.)]);
    }

    #[test]
    fn raw_selection_follows_edited_storage_and_snapshots_keep_duplicate_ids() {
        let mut world = World::new(4, 4, Area::Mines, 1);
        let mut retired = Entity::new(5, "oBow", Vec2::default());
        retired.alive = false;
        world.entities = vec![
            retired,
            Entity::new(2, "oRock", Vec2::default()),
            Entity::new(5, "oBomb", Vec2::default()),
        ];

        assert_eq!(world.entity(5).unwrap().object, "oBomb");
        assert_eq!(world.stored_entity(5).unwrap().object, "oBow");
        assert!(world.has_stored("oBow"));
        assert!(!world.has_live("oBow"));
        assert_eq!(world.first_live("oBomb").unwrap().id, 5);
        assert!(world.stored_object(5, "oBomb").is_some());
        let ids = world.snapshot_entity_ids(|_| true);
        world.stored_entity_mut(5).unwrap().state = 7;
        assert_eq!(world.entities[0].state, 7);
        world.entities.swap(0, 2);
        assert_eq!(world.stored_entity(5).unwrap().object, "oBomb");
        world.entities[0].id = 8;
        assert_eq!(world.stored_entity_index(5), Some(2));
        assert!(world.entity(5).is_none());
        world.entities.clear();
        assert_eq!(ids, [5, 2, 5]);
        assert!(world.stored_entity(5).is_none());
    }
}

#[cfg(test)]
mod geometry_tests {
    use super::*;

    #[test]
    fn render_history_captures_previous_arrow_rotation_by_instance_identity() {
        let mut game = Game::shell(17, RulesPreset::Classic);
        let arrow_id = game.world.spawn("oArrow", Vec2::new(80.0, 64.0));
        let bone_id = game.world.spawn("oFishBone", Vec2::new(96.0, 64.0));
        let previous_rotation = std::f64::consts::PI - 0.1;
        game.world
            .entity_mut(arrow_id)
            .unwrap()
            .data
            .insert("rotation".into(), previous_rotation);
        let key = {
            let arrow = game.world.entity(arrow_id).unwrap();
            (arrow.id, arrow.creation_serial)
        };
        game.capture_draw_view();
        game.world
            .entity_mut(arrow_id)
            .unwrap()
            .data
            .insert("rotation".into(), -std::f64::consts::PI + 0.1);

        let hash_before_capture = game.state_hash();
        game.capture_render_history();

        assert_eq!(
            game.render_history.arrow_rotation.get(&key),
            Some(&previous_rotation)
        );
        let fish_bone = game.world.entity(bone_id).unwrap();
        assert!(
            !game
                .render_history
                .arrow_rotation
                .contains_key(&(fish_bone.id, fish_bone.creation_serial))
        );
        assert_eq!(game.state_hash(), hash_before_capture);

        let mut first_frame = Game::shell(18, RulesPreset::Classic);
        let newborn = first_frame.world.spawn("oArrow", Vec2::new(120.0, 96.0));
        first_frame
            .world
            .entity_mut(newborn)
            .unwrap()
            .data
            .insert("rotation".into(), 0.75);
        first_frame.capture_render_history();
        assert!(
            first_frame.render_history.arrow_rotation.is_empty(),
            "no prior Draw snapshot means newborns have no stale angle"
        );
    }

    #[test]
    fn collision_events_use_current_sprite_not_movement_override() {
        let mut e = Entity::new(1, "oSnake", Vec2::new(32.0, 48.0));
        e.sprite = "sRunLeft".into();
        e.animation = 2.0;
        for (name, value) in [
            ("collision_left", -2.0),
            ("collision_top", -3.0),
            ("collision_right", 4.0),
            ("collision_bottom", 5.0),
        ] {
            e.data.insert(name.into(), value);
        }
        assert_eq!(e.bounds(), Rect::new(30.0, 45.0, 6.0, 8.0));
        assert_eq!(e.sprite_bounds(), Rect::new(26.0, 42.0, 12.0, 14.0));
        e.facing = -1;
        assert_eq!(
            e.sprite_bounds(),
            Rect::new(26.0, 42.0, 12.0, 14.0),
            "enemy draw mirroring does not write image_xscale"
        );
        e.data.insert("image_xscale".into(), -1.0);
        assert_eq!(e.sprite_bounds(), Rect::new(27.0, 42.0, 12.0, 14.0));
    }

    #[test]
    fn player_sprite_changes_and_source_mirroring_are_separate_from_movement() {
        let mut p = Player {
            pos: Vec2::new(32.0, 48.0),
            facing: -1,
            ..Player::default()
        };
        assert_eq!(p.bounds(), Rect::new(27.0, 40.0, 10.0, 16.0));
        assert_eq!(p.sprite_bounds(), Rect::new(26.0, 40.0, 12.0, 16.0));
        p.facing = 1;
        assert_eq!(
            p.sprite_bounds(),
            Rect::new(26.0, 40.0, 12.0, 16.0),
            "changing facing does not execute the source Draw event"
        );
        p.data.insert("image_xscale".into(), -1.0);
        assert_eq!(p.sprite_bounds(), Rect::new(27.0, 40.0, 12.0, 16.0));
        p.sprite = "sDuckLeft".into();
        assert_eq!(p.sprite_bounds(), Rect::new(25.0, 47.0, 15.0, 9.0));
        assert_eq!(p.bounds(), Rect::new(27.0, 40.0, 10.0, 16.0));
    }

    #[test]
    fn empty_or_nonfinite_rectangles_never_collide() {
        let occupied = Rect::new(-10.0, -10.0, 20.0, 20.0);
        for invalid in [
            Rect::new(0.0, 0.0, 0.0, 1.0),
            Rect::new(0.0, 0.0, 1.0, 0.0),
            Rect::new(0.0, 0.0, -1.0, 2.0),
            Rect::new(0.0, 0.0, f64::INFINITY, 1.0),
            Rect::new(f64::NAN, 0.0, 1.0, 1.0),
        ] {
            assert!(!invalid.intersects(occupied));
            assert!(!occupied.intersects(invalid));
            assert!(!invalid.contains(Vec2::default()));
        }
    }

    #[test]
    fn solid_queries_include_live_dynamic_masks_and_open_room_void() {
        let mut world = World::new(4, 4, Area::Ice, 9);
        assert!(!world.solid_at(-1.0, 10.0));
        assert!(!world.solid_at(65.0, 10.0));
        assert!(!world.collides(Rect::new(-8.0, -8.0, 8.0, 8.0)));
        world.set_tile(0, 0, "oHardBlock");
        assert!(world.solid_at(1.0, 1.0));
        let mut block = Entity::new(11, "oPushBlock", Vec2::new(32.0, 32.0));
        // The probe must use the source sprite mask rather than this unrelated
        // platform movement override.
        for (name, value) in [
            ("collision_left", 50.0),
            ("collision_top", 50.0),
            ("collision_right", 51.0),
            ("collision_bottom", 51.0),
        ] {
            block.data.insert(name.into(), value);
        }
        world.entities.push(block);
        let probe = Vec2::new(35.0, 35.0);
        assert!(world.solid_at(probe.x, probe.y));
        assert!(!world.solid_point_except(probe, 11));
        assert!(!world.collides(Rect::new(35.0, 35.0, 1.0, 1.0)));
        assert!(world.collides_except(Rect::new(35.0, 35.0, 1.0, 1.0), 0));
        world.entities[0].held = true;
        assert!(!world.solid_at(probe.x, probe.y));
        world.entities[0].held = false;
        world.entities[0].solid = false;
        assert!(!world.solid_at(probe.x, probe.y));
        world.entities[0].solid = true;
        world.entities[0].alive = false;
        assert!(!world.solid_at(probe.x, probe.y));
        assert!(Tile::new("oDark").is_destructible());
        assert!(Tile::new("oSolid").is_destructible());
        assert!(!Tile::new("oHardBlock").is_destructible());
        assert!(!Tile::new("oLavaSolid").is_destructible());
    }

    #[test]
    fn active_source_solid_point_uses_family_activity_and_includes_held_targets() {
        let mut world = World::new(8, 8, Area::Mines, 9);
        let tile_point = Vec2::new(16.0, 16.0);
        world.set_tile(1, 1, "oHardBlock");
        assert!(world.solid_point_active(tile_point, CollisionPrecision::BoundingBox, None));
        world.tiles[world.width + 1].engine_active = false;
        assert!(!world.solid_point_active(tile_point, CollisionPrecision::BoundingBox, None));

        let point = Vec2::new(44.0, 44.0);
        let mut block = Entity::new(21, "oPushBlock", Vec2::new(40.0, 40.0));
        block.solid = false;
        block.held = true;
        assert!(!crate::catalog::object("oPushBlock").unwrap().solid);
        assert!(block.mask_contains(point, CollisionPrecision::BoundingBox));
        world.entities.push(block);
        assert!(world.solid_point_active(point, CollisionPrecision::BoundingBox, None));
        assert!(!world.solid_point_active(point, CollisionPrecision::BoundingBox, Some(21)));

        let mut second_block = Entity::new(22, "oPushBlock", Vec2::new(40.0, 40.0));
        second_block.held = true;
        world.entities.push(second_block);
        assert!(world.solid_point_active(point, CollisionPrecision::BoundingBox, Some(21)));
        world.entities[1].engine_active = false;
        assert!(!world.solid_point_active(point, CollisionPrecision::BoundingBox, Some(21)));
    }

    #[test]
    fn active_source_solid_point_uses_precision_and_rejects_engine_solid_impostors() {
        let mut world = World::new(8, 8, Area::Mines, 9);
        let point = Vec2::new(80.0, 80.0);
        let dark_fall = Entity::new(31, "oDarkFall", point);
        assert!(dark_fall.mask_contains(point, CollisionPrecision::BoundingBox));
        assert!(!dark_fall.mask_contains(point, CollisionPrecision::Precise));
        world.entities.push(dark_fall);
        assert!(world.solid_point_active(point, CollisionPrecision::BoundingBox, None));
        assert!(!world.solid_point_active(point, CollisionPrecision::Precise, None));

        let precise_point = Vec2::new(81.0, 80.0);
        assert!(world.solid_point_active(precise_point, CollisionPrecision::Precise, None));
        assert!(!world.solid_point_active(precise_point, CollisionPrecision::Precise, Some(31)));

        let second_dark_fall = Entity::new(32, "oDarkFall", point);
        assert!(second_dark_fall.mask_contains(precise_point, CollisionPrecision::Precise));
        world.entities.push(second_dark_fall);
        assert!(world.solid_point_active(precise_point, CollisionPrecision::Precise, Some(31)));
        world.entities[1].engine_active = false;

        let mut engine_solid = Entity::new(33, "oBasketball", point);
        assert!(crate::catalog::object("oBasketball").unwrap().solid);
        assert!(!crate::catalog::is_a("oBasketball", "oSolid"));
        assert!(engine_solid.mask_contains(point, CollisionPrecision::BoundingBox));
        engine_solid.solid = true;
        world.entities.push(engine_solid);
        assert!(!world.solid_point_active(point, CollisionPrecision::BoundingBox, Some(31)));

        world.entities[0].engine_active = false;
        assert!(!world.solid_point_active(precise_point, CollisionPrecision::Precise, None));
    }

    #[test]
    fn engine_clock_starts_per_room_and_wraps_like_source() {
        let mut game = Game::shell(1, RulesPreset::Classic);
        assert_eq!(game.engine_time(), 1);
        game.level_tick = 1;
        assert_eq!(game.engine_time(), 2);
        game.tick = 999;
        game.level_tick = 0;
        assert_eq!(game.engine_time(), 1);
        assert_eq!(game.tick, 999, "room clock does not modify replay lifetime");
        game.level_tick = 99_999_999;
        assert_eq!(game.engine_time(), 100_000_000);
        game.level_tick = 100_000_000;
        assert_eq!(game.engine_time(), 0);
        game.level_tick = 100_000_001;
        assert_eq!(game.engine_time(), 1);
    }

    #[test]
    fn source_shop_ice_sprite_blocks_player_in_actual_step() {
        let mut game = Game::shell(1, RulesPreset::Classic);
        game.world = World::new(16, 12, Area::Mines, 1);
        game.world.set_tile_row(0..16, 8, "oBrick");
        game.world.set_tile(5, 7, "oSolid");
        let id = game.world.spawn("oTerrainMetadata", Vec2::new(88.0, 120.0));
        game.world
            .entity_mut(id)
            .unwrap()
            .text
            .insert("terrain_sprite".into(), "sIceBlock".into());
        game.player.place_at(Vec2::new(75.0, 120.0));
        game.player.state = PlayerState::Standing;
        game.player.grounded = true;
        for _ in 0..30 {
            game.step(&frame!(right));
            assert!(
                game.player.pos.x <= 75.0,
                "shop wall escaped at tick {}: {:?}",
                game.tick,
                game.player.pos
            );
        }
    }

    #[test]
    fn wide_authored_solid_supports_player_beyond_its_storage_cell() {
        let mut game = Game::shell(1, RulesPreset::Classic);
        game.world = World::new(16, 12, Area::Mines, 1);
        game.world.set_tile(5, 7, "oTitleLogo");
        game.player.place_at(Vec2::new(200.0, 104.0));
        game.player.state = PlayerState::Standing;
        game.player.grounded = true;
        for _ in 0..30 {
            game.step(&InputFrame::default());
            assert_eq!(
                game.player.pos.y, 104.0,
                "wide source solid lost support at tick {}",
                game.tick
            );
        }
    }

    #[test]
    fn tile_queries_use_source_thickness_extents_and_explicit_sprites() {
        let mut world = World::new(16, 12, Area::Mines, 1);
        world.set_tile(2, 3, "oThinIce");
        assert!(world.solid_at(35.0, 56.0));
        assert!(!world.solid_at(35.0, 57.0));
        assert!(!world.collides(Rect::new(35.0, 57.0, 1.0, 1.0)));
        world.set_tile(4, 3, "oMoai");
        assert!(world.solid_at(70.0, 100.0));
        assert!(world.collides(Rect::new(70.0, 100.0, 1.0, 1.0)));
        world.set_tile(10, 3, "oSolid");
        assert!(
            !world.solid_at(165.0, 50.0),
            "an abstract object has no implicit mask"
        );
        let id = world.spawn("oTerrainMetadata", Vec2::new(168.0, 56.0));
        world
            .entity_mut(id)
            .unwrap()
            .text
            .insert("terrain_sprite".into(), "sIceBlock".into());
        assert!(world.solid_at(165.0, 50.0));
        world.entity_mut(id).unwrap().alive = false;
        assert!(!world.solid_at(165.0, 50.0));
    }

    #[test]
    fn explicit_tile_sprite_can_narrow_or_extend_beyond_family_defaults() {
        let mut world = World::new(40, 12, Area::Mines, 1);
        world.set_tile(2, 3, "oBlock");
        let id = world.spawn("oTerrainMetadata", Vec2::new(40.0, 56.0));
        world
            .entity_mut(id)
            .unwrap()
            .text
            .insert("terrain_sprite".into(), "sThinIce1".into());
        assert!(world.tiles_point(Vec2::new(35.0, 56.0), "oSolid"));
        assert!(!world.tiles_point(Vec2::new(35.0, 57.0), "oSolid"));
        assert!(!world.collides(Rect::new(35.0, 57.0, 1.0, 1.0)));
        world
            .entity_mut(id)
            .unwrap()
            .text
            .insert("terrain_sprite".into(), "sCopy".into());
        // sCopy's 144-pixel width exceeds the oSolid family's widest default
        // mask (sTitle at 128 pixels). Broad-phase bounds cannot truncate it.
        assert!(world.tiles_point(Vec2::new(170.0, 50.0), "oSolid"));
        assert!(world.collides(Rect::new(170.0, 50.0, 1.0, 1.0)));
        assert!(!world.tiles_point(Vec2::new(31.9995, 50.0), "oSolid"));
        assert!(!world.tiles_point(Vec2::new(f64::NAN, 50.0), "oSolid"));
    }

    #[test]
    fn tile_collision_queries_use_the_bound_source_metadata_instance() {
        let mut world = World::new(40, 12, Area::Mines, 1);
        world.set_tile(2, 3, "oBlock");
        let decoy = world.spawn("oTerrainMetadata", Vec2::new(40.0, 56.0));
        world
            .entity_mut(decoy)
            .unwrap()
            .text
            .insert("terrain_sprite".into(), "sThinIce1".into());
        let selected = world.spawn("oTerrainMetadata", Vec2::new(40.0, 56.0));
        world
            .entity_mut(selected)
            .unwrap()
            .text
            .insert("terrain_sprite".into(), "sBlock".into());
        let tile_index = 3 * world.width + 2;
        world.tiles[tile_index].source_metadata_id = Some(selected);
        let point = Vec2::new(35.0, 57.0);

        assert!(
            world
                .tile_collision_mask(2, 3)
                .contains(point, CollisionPrecision::Precise)
        );
        assert!(world.tiles_point_precision(point, "oSolid", CollisionPrecision::Precise));
    }

    #[test]
    fn terrain_broad_phase_preserves_animated_and_oversized_override_queries() {
        let mut world = World::new(40, 24, Area::Mines, 1);
        world.set_tile(2, 3, "oSolid");
        let id = world.spawn("oTerrainMetadata", Vec2::new(40.0, 56.0));
        for sprite in [
            "sThinIce1",
            "sExplosion",
            "sCopy",
            "sSlashRight",
            "sIntroBG",
            "sLavaSpray",
        ] {
            world
                .entity_mut(id)
                .unwrap()
                .text
                .insert("terrain_sprite".into(), sprite.into());
            for frame in [0.0, 1.0, 4.0, 9.0] {
                world.entity_mut(id).unwrap().animation = frame;
                let mask = world.tile_collision_mask(2, 3);
                for x in [
                    6.0, 15.9995, 16.0, 31.9995, 32.0, 48.0, 64.0, 96.0, 170.0, 192.0, 511.0, 512.0,
                ] {
                    for y in [
                        26.0, 39.0, 40.0, 47.9995, 48.0, 55.0, 56.0, 57.0, 64.0, 80.0, 303.0, 304.0,
                    ] {
                        for precision in
                            [CollisionPrecision::BoundingBox, CollisionPrecision::Precise]
                        {
                            let point = Vec2::new(x, y);
                            assert_eq!(
                                world.tiles_point_precision(point, "oSolid", precision),
                                mask.contains(point, precision),
                                "point {sprite}/{frame}/{point:?}"
                            );
                            let end = Vec2::new(x + 3.0, y);
                            assert_eq!(
                                world.tiles_line_precision(point, end, "oSolid", precision),
                                mask.intersects_axis_line(point, end, precision),
                                "line {sprite}/{frame}/{point:?}"
                            );
                            for second in [point, Vec2::new(x - 2.5, y + 0.25)] {
                                assert_eq!(
                                    world.rectangle_family_except(
                                        point, second, "oSolid", None, precision
                                    ),
                                    mask.intersects_rectangle(point, second, precision),
                                    "raw {sprite}/{frame}/{point:?}/{second:?}"
                                );
                            }
                            let rect = Rect::new(x, y, 3.0, 2.0);
                            assert_eq!(
                                world.tiles_collide_precision(rect, "oSolid", precision),
                                mask.intersects(rect, precision),
                                "rect {sprite}/{frame}/{point:?}"
                            );
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn raw_rectangle_conservatively_filters_extreme_endpoints_and_short_storage() {
        let mut world = World::new(10, 10, Area::Mines, 1);
        world.set_tile(1, 1, "oBlock");
        world.tiles.truncate(12);
        let prec = CollisionPrecision::BoundingBox;
        let a = Vec2::new(f64::MAX, f64::MAX);
        let b = Vec2::new(-f64::MAX, -f64::MAX);
        assert!(world.rectangle_family_except(a, b, "oSolid", None, prec));
        world.tiles[11].engine_active = false;
        assert!(!world.rectangle_family_except(a, b, "oSolid", None, prec));
    }

    #[test]
    fn source_tile_collision_queries_skip_inactive_instances_without_changing_world_queries() {
        let mut world = World::new(8, 8, Area::Mines, 1);
        world.set_tile(2, 2, "oBlock");
        let index = 2 * world.width + 2;
        let point = Vec2::new(32.0, 40.0);
        let line_start = Vec2::new(31.0, 40.0);
        let line_end = Vec2::new(33.0, 40.0);
        let probe = MaskProbe::Point(point, CollisionPrecision::BoundingBox);
        let rect = Rect::new(32.0, 40.0, 1.0, 1.0);

        assert!(probe.tiles(&world, "oSolid", TileMaskScope::Active));
        assert!(world.tiles_line_active_precision(
            line_start,
            line_end,
            "oSolid",
            CollisionPrecision::Precise
        ));
        assert!(world.tiles_collide_active_precision(
            rect,
            "oSolid",
            CollisionPrecision::BoundingBox
        ));

        world.tiles[index].engine_active = false;

        // Existing broad World queries intentionally continue to inspect all
        // stored terrain. Source collision adapters must opt into activity.
        assert!(world.tiles_point(point, "oSolid"));
        assert!(world.tiles_line_precision(
            line_start,
            line_end,
            "oSolid",
            CollisionPrecision::Precise
        ));
        assert!(world.tiles_collide_precision(rect, "oSolid", CollisionPrecision::BoundingBox));
        assert!(!probe.tiles(&world, "oSolid", TileMaskScope::Active));
        assert!(!world.tiles_line_active_precision(
            line_start,
            line_end,
            "oSolid",
            CollisionPrecision::Precise
        ));
        assert!(!world.tiles_collide_active_precision(
            rect,
            "oSolid",
            CollisionPrecision::BoundingBox
        ));
    }

    #[test]
    fn stun_status_retains_source_boolean_after_throw_countdown() {
        let mut player = Player::default();
        assert!(!player.is_stunned());
        player.stun = 1;
        assert!(player.is_stunned());
        player.stun = 0;
        player.state = PlayerState::Stunned;
        assert!(player.is_stunned());
        player.state = PlayerState::Standing;
        assert!(!player.is_stunned());
    }

    #[test]
    fn ladder_family_excludes_decorative_rope_cap() {
        for name in ["oLadderOrange", "oLadderTop", "oVine", "oVineTop", "oRope"] {
            assert!(Tile::new(name).is_ladder(), "{name}");
        }
        assert!(!Tile::new("oRopeTop").is_ladder());
        assert!(!Tile::new("oRopeSegment").is_ladder());
    }

    #[test]
    fn tile_queries_follow_authoritative_terrain_animation_frame() {
        let mut world = World::new(12, 12, Area::Boss, 16);
        world.set_tile(5, 5, "oLavaSolid");
        let id = world.spawn("oTerrainMetadata", Vec2::new(88.0, 88.0));
        world
            .entity_mut(id)
            .unwrap()
            .text
            .insert("terrain_sprite".into(), "sLavaTop".into());
        assert_eq!(world.tile_bounds(5, 5).y, 81.0);
        // collision_point uses the aggregate cached integer bbox even when
        // this frame's visual/rectangle bounds begin one pixel lower.
        assert!(world.tiles_point(Vec2::new(80.0, 80.0), "oSolid"));
        world.entity_mut(id).unwrap().animation = 1.0;
        assert_eq!(world.tile_bounds(5, 5).y, 80.0);
        assert!(world.tiles_point(Vec2::new(80.0, 80.0), "oSolid"));
        assert!(world.tiles_collide(Rect::new(80.0, 80.0, 1.0, 1.0), "oSolid"));
    }

    #[test]
    fn shared_world_queries_keep_explicit_source_precision() {
        let mut world = World::new(12, 12, Area::Ice, 9);
        world.set_tile(5, 5, "oDarkFall");
        let p = Vec2::new(80.0, 80.0);
        assert!(world.tiles_point(p, "oSolid"));
        assert!(!world.tiles_point_precision(p, "oSolid", CollisionPrecision::Precise));
        assert!(world.tiles_point_precision(
            Vec2::new(81.0, 80.0),
            "oSolid",
            CollisionPrecision::Precise
        ));
        assert!(!world.tiles_collide_precision(
            Rect::new(80.0, 80.0, 1.0, 1.0),
            "oSolid",
            CollisionPrecision::Precise
        ));
        let entity = Entity::new(1, "oDarkFall", p);
        assert!(entity.mask_contains(p, CollisionPrecision::BoundingBox));
        assert!(!entity.mask_contains(p, CollisionPrecision::Precise));
    }

    #[test]
    fn game_step_fractional_webball_events_preserve_transparent_and_opaque_contacts() {
        // Canonical executable dispatch -> 0x4AD1A0 -> 0x48A4F0, independently
        // evaluated with original Rock/WebBall mask bytes: all sixteen corner
        // placements miss, and all sixteen interior controls hit.
        for (rock_pos, expected_state) in [(72.0, 0), (76.0, 1)] {
            for qx in [0.0, 0.25, 0.5, 0.75] {
                for qy in [0.0, 0.25, 0.5, 0.75] {
                    let mut game = Game::shell(1, RulesPreset::Classic);
                    game.world = World::new(16, 12, Area::Mines, 1);
                    game.player.place_at(Vec2::new(24.0, 24.0));
                    game.world.spawn("oRock", Vec2::new(rock_pos, rock_pos));
                    let id = game.world.spawn("oWebBall", Vec2::new(79.0 + qx, 82.0));
                    let web = game.world.entity_mut(id).unwrap();
                    web.vel = Vec2::new(1.0, -2.0 + qy);
                    web.data.insert("life".into(), 50.0);

                    game.step(&InputFrame::default());

                    let web = game.world.entity(id).unwrap();
                    assert_eq!(web.pos, Vec2::new(80.0 + qx, 80.0 + qy));
                    assert_eq!(
                        web.state, expected_state,
                        "rock={rock_pos}, qx={qx}, qy={qy}"
                    );
                }
            }
        }
    }
}

#[cfg(test)]
mod canonical_rng_stage_one_tests {
    use super::*;

    // Frozen independently from executable bytes plus Python arithmetic.
    // These are static predictions, not original-runtime captures.
    const CANONICAL: [(u32, [(u32, u64, u32); 8]); 5] = [
        (
            0,
            [
                (1, 0x3df0000000000000, 0),
                (134775814, 0x3fa011080c000000, 1),
                (3698175007, 0x3feb8db583e00000, 51),
                (870078620, 0x3fc9ee2c4e000000, 12),
                (1172187917, 0x3fd1778ac3400000, 16),
                (2884733762, 0x3fe57e3168400000, 40),
                (1368768587, 0x3fd4657012c00000, 19),
                (694906232, 0x3fc4b5b6bc000000, 9),
            ],
        ),
        (
            1,
            [
                (134775814, 0x3fa011080c000000, 1),
                (3698175007, 0x3feb8db583e00000, 51),
                (870078620, 0x3fc9ee2c4e000000, 12),
                (1172187917, 0x3fd1778ac3400000, 16),
                (2884733762, 0x3fe57e3168400000, 40),
                (1368768587, 0x3fd4657012c00000, 19),
                (694906232, 0x3fc4b5b6bc000000, 9),
                (1598751577, 0x3fd7d2c0d6400000, 22),
            ],
        ),
        (
            42,
            [
                (1365616851, 0x3fd4596a34c00000, 19),
                (3768653856, 0x3fec142304000000, 52),
                (882243745, 0x3fca4afc50800000, 12),
                (673767206, 0x3fc4146f93000000, 9),
                (84669375, 0x3f942fcefc000000, 1),
                (3638705852, 0x3feb1c47d7800000, 50),
                (3131320749, 0x3fe7548535a00000, 43),
                (1705058, 0x3f3a046200000000, 0),
            ],
        ),
        (
            2147483648,
            [
                (2147483649, 0x3fe0000000200000, 30),
                (2282259462, 0x3fe1011080c00000, 31),
                (1550691359, 0x3fd71b6b07c00000, 21),
                (3017562268, 0x3fe67b8b13800000, 42),
                (3319671565, 0x3fe8bbc561a00000, 46),
                (737250114, 0x3fc5f8c5a1000000, 10),
                (3516252235, 0x3fea32b809600000, 49),
                (2842389880, 0x3fe52d6daf000000, 39),
            ],
        ),
        (
            4294967295,
            [
                (4160191484, 0x3feefeef7f800000, 58),
                (866343917, 0x3fc9d1adf6800000, 12),
                (2231304098, 0x3fe09fdff4400000, 31),
                (567969323, 0x3fc0ed4315800000, 7),
                (3754609368, 0x3febf9595b000000, 52),
                (105731641, 0x3f993558e4000000, 1),
                (2042630942, 0x3fde7004c7800000, 28),
                (4086028183, 0x3fee717af2e00000, 57),
            ],
        ),
    ];

    #[test]
    fn canonical_raw_unit_and_range_match_frozen_independent_vectors() {
        for (seed, draws) in CANONICAL {
            let mut raw = Rng::new_canonical(seed);
            let mut unit = Rng::new_canonical(seed);
            let mut range = Rng::new_canonical(seed);
            for (state, unit_bits, selected) in draws {
                assert_eq!(raw.next_u64(), u64::from(state));
                assert_eq!(unit.unit().to_bits(), unit_bits);
                assert_eq!(range.range(60), selected);
                for rng in [&raw, &unit, &range] {
                    assert_eq!(rng.state_bits(), u64::from(state));
                    assert_eq!(rng.algorithm(), RngAlgorithm::Gm8Lcg32V1);
                }
            }
        }
    }

    #[test]
    fn canonical_zero_width_draws_while_legacy_zero_width_keeps_old_behavior() {
        let mut canonical = Rng::new_canonical(0);
        assert_eq!(canonical.range(0), 0);
        assert_eq!(canonical.state_bits(), 1);
        let mut zero_source = Rng::new_canonical(0);
        assert_eq!(zero_source.source_rand(10, 9), Ok(10));
        assert_eq!(zero_source.state_bits(), 1);
        let mut zero_chance = Rng::new_canonical(0);
        assert!(!zero_chance.chance(0, 0));
        assert_eq!(zero_chance.state_bits(), 1);
        let mut legacy = Rng::legacy(u64::MAX);
        assert_eq!(legacy.range(0), 0);
        assert_eq!(legacy.state_bits(), u64::MAX);
    }

    #[test]
    fn signed_source_widths_match_independent_floor_vectors() {
        let vectors: &[(u32, i32, i64, u32)] = &[
            (0, -99, -1, 1),
            (0, -1, -1, 1),
            (0, 0, 0, 1),
            (0, 1, 0, 1),
            (0, 2, 0, 1),
            (0, 60, 0, 1),
            (0, 901, 0, 1),
            (0, 1200, 0, 1),
            (0, 2097152, 0, 1),
            (1, -99, -4, 134775814),
            (1, -1, -1, 134775814),
            (1, 0, 0, 134775814),
            (1, 1, 0, 134775814),
            (1, 2, 0, 134775814),
            (1, 60, 1, 134775814),
            (1, 901, 28, 134775814),
            (1, 1200, 37, 134775814),
            (1, 2097152, 65808, 134775814),
            (42, -99, -32, 1365616851),
            (42, -1, -1, 1365616851),
            (42, 0, 0, 1365616851),
            (42, 1, 0, 1365616851),
            (42, 2, 0, 1365616851),
            (42, 60, 19, 1365616851),
            (42, 901, 286, 1365616851),
            (42, 1200, 381, 1365616851),
            (42, 2097152, 666805, 1365616851),
            (2147483648, -99, -50, 2147483649),
            (2147483648, -1, -1, 2147483649),
            (2147483648, 0, 0, 2147483649),
            (2147483648, 1, 0, 2147483649),
            (2147483648, 2, 1, 2147483649),
            (2147483648, 60, 30, 2147483649),
            (2147483648, 901, 450, 2147483649),
            (2147483648, 1200, 600, 2147483649),
            (2147483648, 2097152, 1048576, 2147483649),
            (4294967295, -99, -96, 4160191484),
            (4294967295, -1, -1, 4160191484),
            (4294967295, 0, 0, 4160191484),
            (4294967295, 1, 0, 4160191484),
            (4294967295, 2, 1, 4160191484),
            (4294967295, 60, 58, 4160191484),
            (4294967295, 901, 872, 4160191484),
            (4294967295, 1200, 1162, 4160191484),
            (4294967295, 2097152, 2031343, 4160191484),
        ];
        for &(seed, width, expected, state) in vectors {
            let mut rng = Rng::new_canonical(seed);
            assert_eq!(rng.source_rand(0, width - 1), Ok(expected));
            assert_eq!(rng.state_bits(), u64::from(state));
        }
        let mut inclusive = Rng::new_canonical(42);
        assert_eq!(inclusive.source_rand(1, 60), Ok(20));
        let mut reversed = Rng::new_canonical(42);
        assert_eq!(reversed.source_rand(100, 0), Ok(68));
        let mut max_endpoint = Rng::new_canonical(42);
        assert_eq!(
            max_endpoint.source_rand(i32::MAX, i32::MAX),
            Ok(i64::from(i32::MAX))
        );
        let mut min_endpoint = Rng::new_canonical(42);
        assert_eq!(
            min_endpoint.source_rand(i32::MIN, i32::MIN),
            Ok(i64::from(i32::MIN))
        );
    }

    #[test]
    fn unsupported_source_widths_and_legacy_calls_do_not_draw() {
        let mut rng = Rng::new_canonical(42);
        assert_eq!(
            rng.source_rand(0, 1 << 21),
            Err(SourceRandError::UnsupportedWidth((1 << 21) + 1))
        );
        assert_eq!(
            rng.source_rand(0, -(1 << 21) - 2),
            Err(SourceRandError::UnsupportedWidth(-(1 << 21) - 1))
        );
        assert_eq!(rng.state_bits(), 42);
        let mut legacy = Rng::legacy(u64::MAX);
        assert_eq!(
            legacy.source_rand(0, 0),
            Err(SourceRandError::RequiresCanonicalAlgorithm)
        );
        assert_eq!(legacy.state_bits(), u64::MAX);
    }

    #[test]
    fn canonical_seed_validation_rejects_full_width_legacy_seeds_without_truncation() {
        assert_eq!(
            Rng::try_canonical(u64::from(u32::MAX))
                .unwrap()
                .state_bits(),
            u64::from(u32::MAX)
        );
        for seed in [1_u64 << 32, (1_u64 << 53) + 1, u64::MAX] {
            assert_eq!(Rng::try_canonical(seed).unwrap_err(), RngSeedError { seed });
            assert_eq!(Rng::legacy(seed).state_bits(), seed);
        }
    }

    #[test]
    fn legacy_raw_draws_match_frozen_port_vectors_for_all_64_seed_bits() {
        let cases: &[(u64, [u64; 3])] = &[
            (
                0,
                [
                    16294208416658607535,
                    7960286522194355700,
                    487617019471545679,
                ],
            ),
            (
                1,
                [
                    10451216379200822465,
                    13757245211066428519,
                    17911839290282890590,
                ],
            ),
            (
                42,
                [
                    13679457532755275413,
                    2949826092126892291,
                    5139283748462763858,
                ],
            ),
            (
                4294967295,
                [
                    8336509955162079680,
                    6998667510010663860,
                    17170758627551043187,
                ],
            ),
            (
                4294967296,
                [
                    14135772400868000056,
                    4011968247314693437,
                    12634733894835514069,
                ],
            ),
            (
                9007199254740993,
                [
                    386430782533759031,
                    13113306883110016354,
                    5451226349904013435,
                ],
            ),
            (
                18446744073709551615,
                [
                    16490336266968443936,
                    16834447057089888969,
                    4048727598324417001,
                ],
            ),
        ];
        for &(seed, words) in cases {
            let mut rng = Rng::legacy(seed);
            for expected in words {
                assert_eq!(rng.next_u64(), expected);
            }
            assert_eq!(rng.algorithm(), RngAlgorithm::LegacySplitMix64V1);
        }
    }

    #[test]
    fn historical_untagged_and_explicit_tagged_legacy_imports_preserve_state() {
        for encoded in [
            r#"{"state":18446744073709551615}"#,
            r#"{"algorithm":"legacy_splitmix64_v1","state":18446744073709551615}"#,
        ] {
            let mut rng: Rng = serde_json::from_str(encoded).unwrap();
            assert_eq!(rng.algorithm(), RngAlgorithm::LegacySplitMix64V1);
            assert_eq!(rng.state_bits(), u64::MAX);
            assert_eq!(
                serde_json::to_string(&rng).unwrap(),
                r#"{"state":18446744073709551615}"#
            );
            assert_eq!(rng.next_u64(), 16490336266968443936);
        }
    }

    #[test]
    fn canonical_tagged_state_round_trips_without_changing_next_draw() {
        for state in [0, 1 << 31, u32::MAX] {
            let rng = Rng::new_canonical(state);
            let encoded = serde_json::to_string(&rng).unwrap();
            assert_eq!(
                encoded,
                format!(r#"{{"algorithm":"gm8_lcg32_v1","state":{state}}}"#)
            );
            let mut decoded: Rng = serde_json::from_str(&encoded).unwrap();
            assert_eq!(decoded.algorithm(), RngAlgorithm::Gm8Lcg32V1);
            assert_eq!(decoded.state_bits(), u64::from(state));
            assert_eq!(decoded.next_u64(), rng.clone().next_u64());
        }
    }

    #[test]
    fn malformed_or_unknown_rng_wire_state_is_rejected() {
        for encoded in [
            r#"{"algorithm":"gm8_lcg32_v1","state":4294967296}"#,
            r#"{"algorithm":"gm8_lcg32_v1","state":-1}"#,
            r#"{"algorithm":"gm8_lcg32_v1","state":1.5}"#,
            r#"{"algorithm":"unknown","state":42}"#,
            r#"{"algorithm":null,"state":42}"#,
            r#"{"algorithm":"gm8_lcg32_v1"}"#,
            r#"{"state":42,"state":43}"#,
        ] {
            assert!(serde_json::from_str::<Rng>(encoded).is_err(), "{encoded}");
        }
    }

    #[test]
    fn legacy_rng_wire_bytes_preserve_the_historical_envelope_hash_recipe() {
        #[derive(Serialize)]
        struct Envelope {
            seed: u64,
            rng: Rng,
            after: u32,
        }
        let old = Envelope {
            seed: u64::MAX,
            rng: Rng::legacy(u64::MAX),
            after: 7,
        };
        let encoded = serde_json::to_vec(&old).unwrap();
        assert_eq!(
            encoded,
            br#"{"seed":18446744073709551615,"rng":{"state":18446744073709551615},"after":7}"#
        );
        let hash = encoded
            .into_iter()
            .fold(0xcbf29ce484222325_u64, |hash, byte| {
                (hash ^ u64::from(byte)).wrapping_mul(0x100000001b3)
            });
        // Independently calculated from the literal historical bytes in Python.
        assert_eq!(hash, 0x0a36895396092cd3);
    }
}

#[cfg(test)]
#[path = "model_generated_graphics_tests.rs"]
mod generated_graphics_tests;

#[cfg(test)]
mod source_room_predicate_tests {
    use super::{Game, RulesPreset};

    #[test]
    fn is_level_matches_classic_room_name_truth_table() {
        let mut game = Game::shell(1, RulesPreset::Classic);
        for room in [
            "rTutorial",
            "rLoadLevel",
            "rLevel",
            "rLevel2",
            "rLevel3",
            "rOlmec",
        ] {
            game.world.name = room.into();
            assert!(game.is_level(), "{room}");
        }

        for room in [
            "rTitle",
            "rHighscores",
            "rSun",
            "rMoon",
            "rStars",
            "rEnd",
            "rEndCustom",
            "rNotAClassicLevel",
        ] {
            game.world.name = room.into();
            assert!(!game.is_level(), "{room}");
        }
    }
}
