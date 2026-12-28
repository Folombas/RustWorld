//! The *plan* is the pure-data description of the city: where the river runs,
//! which roads exist, where every building, tree, lamp and flower bed stands.
//!
//! It is generated once at startup (deterministically) and then consumed by the
//! rendering systems in `world`, `city` and `env`. Keeping layout as plain data
//! makes it testable, serialisable later for save games, and independent from
//! Bevy's ECS.

pub mod layout;
mod occupancy;

use bevy::math::Rect;
use bevy::prelude::*;
use std::f32::consts::{FRAC_PI_2, PI};

// ---------------------------------------------------------------------------
// River curve (the river flows along +X through the city centre)
// ---------------------------------------------------------------------------

/// Centre line (Z coordinate) of the river at position `x`.
pub fn river_center_z(x: f32) -> f32 {
    7.0 * (x * 0.011).sin() + 2.5 * (x * 0.027 + 0.7).sin()
}

pub fn river_center(x: f32) -> Vec2 {
    Vec2::new(x, river_center_z(x))
}

/// Unit tangent in +X direction.
pub fn river_tangent(x: f32) -> Vec2 {
    let dz = 7.0 * 0.011 * (x * 0.011).cos() + 2.5 * 0.027 * (x * 0.027 + 0.7).cos();
    Vec2::new(1.0, dz).normalize()
}

/// Unit normal pointing to the *south* bank (+Z side).
pub fn river_normal_south(x: f32) -> Vec2 {
    let t = river_tangent(x);
    Vec2::new(-t.y, t.x)
}

/// A point at `offset` metres from the river centre line (`offset > 0` = south
/// bank, `offset < 0` = north bank). Bank edges are at `±RIVER_HALF_WIDTH`.
pub fn river_offset_point(x: f32, offset: f32) -> Vec2 {
    river_center(x) + river_normal_south(x) * offset
}

/// Polyline following the river at a constant offset. `offset` sign selects the
/// bank, `dist` is the distance from the water's edge (negative = over water).
pub fn river_bank_polyline(x0: f32, x1: f32, step: f32, side: f32, dist: f32) -> Vec<Vec2> {
    let mut pts = Vec::new();
    let mut x = x0;
    while x <= x1 + 0.001 {
        let xc = x.min(x1);
        pts.push(river_offset_point(
            xc,
            side * (crate::config::RIVER_HALF_WIDTH + dist),
        ));
        x += step;
    }
    pts
}

/// Bridge deck span `(z0, z1)` for a bridge centred at `x`.
pub fn bridge_span(x: f32) -> (f32, f32) {
    let zr = river_center_z(x);
    let half = crate::config::RIVER_HALF_WIDTH + 6.0;
    (zr - half, zr + half)
}

// ---------------------------------------------------------------------------
// Specs
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RoadKind {
    Asphalt,
    Cobble,
    Dirt,
}

#[derive(Clone, Debug, PartialEq)]
pub struct RoadSpec {
    /// Centre line of the road (axis aligned).
    pub a: Vec2,
    pub b: Vec2,
    /// Width of the carriageway.
    pub width: f32,
    pub kind: RoadKind,
    /// Sidewalk width on each side (0 = no sidewalks).
    pub sidewalk: f32,
}

impl RoadSpec {
    pub fn horizontal(&self) -> bool {
        (self.b.x - self.a.x).abs() >= (self.b.y - self.a.y).abs()
    }

    #[allow(dead_code)]
    pub fn is_vertical(&self) -> bool {
        !self.horizontal()
    }

    /// Full occupied band including sidewalks.
    pub fn band(&self) -> Rect {
        let half = self.width * 0.5 + self.sidewalk;
        Rect::from_corners(
            vec2(self.a.x.min(self.b.x) - half, self.a.y.min(self.b.y) - half),
            vec2(self.a.x.max(self.b.x) + half, self.a.y.max(self.b.y) + half),
        )
    }
}

/// Curved pedestrian path rendered as a flat ribbon.
#[derive(Clone, Debug, PartialEq)]
pub struct PathSpec {
    pub points: Vec<Vec2>,
    pub width: f32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PlazaKind {
    /// Warm stone paving (main square, manor forecourt).
    Stone,
    /// Modern grey concrete (business district).
    Concrete,
    /// Park paving around fountains.
    Park,
}

#[derive(Clone, Debug, PartialEq)]
pub enum PlazaSpec {
    Rect {
        rect: Rect,
        kind: PlazaKind,
    },
    Disc {
        center: Vec2,
        radius: f32,
        kind: PlazaKind,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BridgeKind {
    Stone,
    Modern,
}

#[derive(Clone, Debug, PartialEq)]
pub struct BridgeSpec {
    pub x: f32,
    pub z0: f32,
    pub z1: f32,
    /// Total deck width (roadway + sidewalks / pedestrian zone).
    pub width: f32,
    /// Width of the central roadway; `0.0` for a pedestrian-only bridge.
    pub roadway: f32,
    pub kind: BridgeKind,
}

impl BridgeSpec {
    pub fn rect(&self) -> Rect {
        Rect::from_corners(
            vec2(self.x - self.width * 0.5, self.z0),
            vec2(self.x + self.width * 0.5, self.z1),
        )
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Facing {
    South,
    North,
    East,
    West,
}

impl Facing {
    /// Yaw (rotation around Y) for `Quat::from_rotation_y`.
    pub fn yaw(self) -> f32 {
        match self {
            Facing::South => 0.0,
            Facing::East => FRAC_PI_2,
            Facing::North => PI,
            Facing::West => -FRAC_PI_2,
        }
    }

    #[allow(dead_code)]
    pub fn dir(self) -> Vec2 {
        match self {
            Facing::South => Vec2::new(0.0, 1.0),
            Facing::North => Vec2::new(0.0, -1.0),
            Facing::East => Vec2::new(1.0, 0.0),
            Facing::West => Vec2::new(-1.0, 0.0),
        }
    }

    /// Half extents (x, z) of a footprint with local width (along facade) and
    /// depth (perpendicular) rotated to this facing.
    pub fn footprint_half(self, width: f32, depth: f32) -> Vec2 {
        match self {
            Facing::South | Facing::North => Vec2::new(width * 0.5, depth * 0.5),
            Facing::East | Facing::West => Vec2::new(depth * 0.5, width * 0.5),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BuildingStyle {
    /// The Mayor's Manor: palatial classical building with portico and wings.
    Manor,
    /// City Hall with dome / clock tower.
    CivicHall,
    /// Theater / assembly hall with pediment and marquee.
    CivicTheater,
    /// Historical townhouse (pastel walls, pitched roof, shop fronts).
    Historic,
    /// Modern glass office tower with neon signage.
    Tower,
    /// Suburban cottage with garden.
    Cottage,
    /// Dense panel apartment block («муравейник»): drab walls, balcony rows.
    PanelBlock,
    /// Shopping centre / boutique row: glass front and a lit sign band.
    Mall,
}

#[derive(Clone, Debug, PartialEq)]
pub struct BuildingSpec {
    /// World-space XZ centre of the footprint.
    pub pos: Vec2,
    pub facing: Facing,
    /// Width along the main facade (local X).
    pub width: f32,
    /// Depth perpendicular to the facade (local Z, front is +Z local).
    pub depth: f32,
    pub floors: u32,
    pub style: BuildingStyle,
    pub wall: Color,
    pub roof: Color,
    pub accent: Color,
    pub seed: u32,
}

impl BuildingSpec {
    pub fn footprint(&self) -> Rect {
        let h = self.facing.footprint_half(self.width, self.depth);
        Rect::from_corners(self.pos - h, self.pos + h)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LampKind {
    Boulevard,
    Promenade,
    Square,
    Street,
    Bridge,
    Park,
    Garden,
    Business,
    Suburb,
}

impl LampKind {
    /// Height of the lamp post in metres.
    pub fn height(self) -> f32 {
        match self {
            LampKind::Boulevard => 4.8,
            LampKind::Promenade => 4.2,
            LampKind::Square => 4.6,
            LampKind::Street => 5.6,
            LampKind::Bridge => 4.4,
            LampKind::Park => 3.8,
            LampKind::Garden => 3.6,
            LampKind::Business => 6.4,
            LampKind::Suburb => 3.6,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct LampSpec {
    pub pos: Vec2,
    pub kind: LampKind,
    /// Whether this lamp owns a real `PointLight` (only lamps in the core get one).
    pub casts_light: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct BenchSpec {
    pub pos: Vec2,
    /// Yaw so that the local +Z (the direction a seated person faces) points along it.
    pub yaw: f32,
}

#[derive(Clone, Debug, PartialEq)]
pub struct FountainSpec {
    pub pos: Vec2,
    /// Outer radius of the stone basin.
    pub radius: f32,
    /// 1 = single bowl, 2 = pedestal + bowl, 3 = three tiers (grand fountain).
    pub tiers: u8,
}

/// Decorative pond (decorative water body, not part of the river simulation).
#[derive(Clone, Debug, PartialEq)]
pub struct PondSpec {
    pub pos: Vec2,
    /// Radius of the water surface.
    pub radius: f32,
    /// Water surface height (relative to city plan y=0).
    pub water_y: f32,
    /// Depth of the pond basin (for the bed mesh).
    pub depth: f32,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum BedShape {
    /// Axis aligned with the bed's local frame (long axis along local X).
    Rect {
        w: f32,
        d: f32,
    },
    Round {
        r: f32,
    },
    /// Circular flower ring (e.g. around a fountain or rotunda).
    Ring {
        inner: f32,
        outer: f32,
    },
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FlowerBedSpec {
    pub pos: Vec2,
    /// Rotates local X to `(cos yaw, -sin yaw)` in world XZ.
    pub yaw: f32,
    pub shape: BedShape,
    /// Index into `FLOWER_PALETTES`.
    pub palette: usize,
    /// Add a clipped boxwood border around the bed.
    pub rim: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TreeKind {
    /// Broad, lush deciduous tree.
    Lush,
    /// Tall columnar poplar.
    Poplar,
    /// Small fruit tree.
    Fruit,
    /// Low bush / shrub.
    Bush,
}

#[derive(Clone, Debug, PartialEq)]
pub struct TreeSpec {
    pub pos: Vec2,
    pub kind: TreeKind,
    pub scale: f32,
    pub variant: u8,
}

#[derive(Clone, Debug, PartialEq)]
pub struct FenceSegment {
    pub a: Vec2,
    pub b: Vec2,
    pub color: Color,
}

#[derive(Clone, Debug, PartialEq)]
pub struct HedgeSpec {
    pub a: Vec2,
    pub b: Vec2,
    pub height: f32,
    pub width: f32,
    pub color: Color,
}

#[derive(Clone, Debug, PartialEq)]
pub struct RotundaSpec {
    pub pos: Vec2,
    pub radius: f32,
}

/// Formal raised lawn parterre (used on paved squares).
#[derive(Clone, Debug, PartialEq)]
pub struct LawnBedSpec {
    pub rect: Rect,
}

// ---------------------------------------------------------------------------
// Statues and slum junk (decorate parks / dense residential outskirts)
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StatueKind {
    /// Tapered obelisk with a sphere on top.
    Obelisk,
    /// Abstract humanoid figure on a pedestal.
    Figure,
}

#[derive(Clone, Debug, PartialEq)]
pub struct StatueSpec {
    pub pos: Vec2,
    /// Yaw of the figure (radians around Y).
    pub yaw: f32,
    pub kind: StatueKind,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum JunkKind {
    /// Rusty metal garage.
    Garage,
    /// Trash container / dumpster.
    Dumpster,
    /// Garbage heap.
    Dump,
}

#[derive(Clone, Debug, PartialEq)]
pub struct JunkSpec {
    pub pos: Vec2,
    pub yaw: f32,
    pub kind: JunkKind,
    pub seed: u32,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct PlanStats {
    pub buildings: usize,
    pub historic: usize,
    pub towers: usize,
    pub cottages: usize,
    pub panel_blocks: usize,
    pub malls: usize,
    pub trees: usize,
    pub lamps: usize,
    pub lit_lamps: usize,
    pub benches: usize,
    pub flower_beds: usize,
    pub fountains: usize,
    pub ponds: usize,
    pub fences: usize,
    pub roads: usize,
    pub sidewalk_pieces: usize,
    pub statues: usize,
    pub junk: usize,
}

impl PlanStats {
    pub fn report(&self) -> String {
        format!(
            "buildings={} (historic={}, towers={}, cottages={}, panels={}, malls={}) trees={} lamps={} (lit={}) benches={} beds={} fountains={} ponds={} fences={} roads={} sidewalk_pieces={} statues={} junk={}",
            self.buildings,
            self.historic,
            self.towers,
            self.cottages,
            self.panel_blocks,
            self.malls,
            self.trees,
            self.lamps,
            self.lit_lamps,
            self.benches,
            self.flower_beds,
            self.fountains,
            self.ponds,
            self.fences,
            self.roads,
            self.sidewalk_pieces,
            self.statues,
            self.junk,
        )
    }
}

/// The complete city plan.
#[derive(Resource, Debug, Default, PartialEq)]
pub struct CityPlan {
    pub roads: Vec<RoadSpec>,
    /// Trimmed, raised sidewalk pieces (generated from the road network).
    pub sidewalks: Vec<Rect>,
    pub paths: Vec<PathSpec>,
    pub plazas: Vec<PlazaSpec>,
    pub bridges: Vec<BridgeSpec>,
    pub buildings: Vec<BuildingSpec>,
    pub lamps: Vec<LampSpec>,
    pub benches: Vec<BenchSpec>,
    pub fountains: Vec<FountainSpec>,
    pub ponds: Vec<PondSpec>,
    pub flower_beds: Vec<FlowerBedSpec>,
    pub trees: Vec<TreeSpec>,
    pub fences: Vec<FenceSegment>,
    pub hedges: Vec<HedgeSpec>,
    pub rotundas: Vec<RotundaSpec>,
    pub lawn_beds: Vec<LawnBedSpec>,
    pub statues: Vec<StatueSpec>,
    pub junk: Vec<JunkSpec>,
    pub stats: PlanStats,
}

/// Flower palettes (index -> colours) shared by the plan and the vegetation builder.
pub const FLOWER_PALETTES: &[&[u32]] = &[
    &[0xE63946, 0xF4A261, 0xFFD166, 0xF1FAEE], // 0: red / orange / yellow / white
    &[0xE76F9E, 0xF7A6C4, 0xC77DFF, 0xFFFFFF], // 1: pink / magenta / violet / white
    &[0x4D7CFE, 0x7AA5FF, 0xFFD166, 0xFFFFFF], // 2: blue / periwinkle / yellow / white
    &[0xF9C74F, 0xF9844A, 0xE63946, 0x9D4EDD], // 3: golden / orange / red / purple
    &[0xFFFFFF, 0xFFE5EC, 0xFFC6D9, 0xC1A1FF], // 4: pastel white / blush / lilac
    &[0x9B5DE5, 0xF15BB5, 0xFEE440, 0x00BBF9], // 5: modern mix
];
