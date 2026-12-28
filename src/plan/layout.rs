//! Deterministic city plan generator.
//!
//! The city is laid out on a hand-designed street grid (north bank: historic
//! centre, main square with the Mayor's Manor, business district; south bank:
//! parks and townhouses; west: rural suburb with cottages and dirt lanes),
//! then filled with buildings, trees, lamps, flower beds etc. using a seeded
//! RNG. An occupancy index keeps scattered trees out of roads and buildings.

use bevy::math::Rect;
use bevy::prelude::*;
use std::f32::consts::{FRAC_PI_2, TAU};

use super::occupancy::Occupancy;
use super::*;
use crate::config::*;
use crate::util::color::hex;
use crate::util::color::palette::*;
use crate::util::color::shade;
use crate::util::rng::Rng;

// ---------------------------------------------------------------------------
// Street grid constants (centre lines, metres)
// ---------------------------------------------------------------------------
const EMB_N_Z: f32 = -48.0; // Embankment Street, north bank
const EMB_S_Z: f32 = 48.0; // Embankment Street, south bank
const UPPER_Z: f32 = -140.0; // Upper Street (split around the Manor)
const SOUTH_PARK_Z: f32 = 136.0; // South Park Road
const WEST_AVE_X: f32 = -160.0;
const EAST_AVE_X: f32 = 128.0;
const GARDEN_X: f32 = -66.0; // Garden Street (north) / Park Lane (south)
const MARKET_X: f32 = 64.0;
const ROSE_X: f32 = -109.0;
const BOUNDARY_X: f32 = 184.0;
const LINDEN_X: f32 = 56.0;
const ORCHARD_Z: f32 = 92.0;

const CITY_X0: f32 = -258.0;
const CITY_X1: f32 = 258.0;
/// Half-length of the city river reach (matches the stone quays).
const RIVER_CITY_HALF_X: f32 = 264.0;

const BRIDGE_XS: [f32; 3] = [WEST_AVE_X, 0.0, EAST_AVE_X];

#[inline]
fn rect(min_x: f32, min_z: f32, max_x: f32, max_z: f32) -> Rect {
    Rect::from_corners(vec2(min_x, min_z), vec2(max_x, max_z))
}

/// Yaw so that local +Z points along `dir`.
#[inline]
fn yaw_facing(dir: Vec2) -> f32 {
    dir.x.atan2(dir.y)
}

/// Yaw so that local +X points along `dir`.
#[inline]
fn yaw_x_along(dir: Vec2) -> f32 {
    (-dir.y).atan2(dir.x)
}

#[inline]
fn near_bridge(x: f32, margin: f32) -> bool {
    BRIDGE_XS.iter().any(|b| (x - b).abs() < margin)
}

fn tree_variant_count(kind: TreeKind) -> u8 {
    match kind {
        TreeKind::Lush => 4,
        TreeKind::Poplar => 2,
        TreeKind::Fruit => 2,
        TreeKind::Bush => 2,
    }
}

/// Build the complete city plan.
pub fn build_city_plan() -> CityPlan {
    PlanBuilder::new(DEFAULT_SEED).build()
}

struct RowOpts {
    min_w: f32,
    max_w: f32,
    floors_min: u32,
    floors_max: u32,
    depth: f32,
    gap: f32,
}

struct PlanBuilder {
    plan: CityPlan,
    occ: Occupancy,
    rng: Rng,
    road_bands: Vec<Rect>,
    bridge_rects: Vec<Rect>,
    courtyards: Vec<Rect>,
}

impl PlanBuilder {
    fn new(seed: u64) -> Self {
        Self {
            plan: CityPlan::default(),
            occ: Occupancy::default(),
            rng: Rng::new(seed),
            road_bands: Vec::new(),
            bridge_rects: Vec::new(),
            courtyards: Vec::new(),
        }
    }

    fn build(mut self) -> CityPlan {
        self.phase_nature();
        self.phase_roads();
        self.phase_bridges();
        self.phase_main_square();
        self.phase_boulevard();
        self.phase_manor_garden();
        self.phase_central_park();
        self.phase_east_park();
        self.phase_landmarks();
        self.phase_historic_blocks();
        self.phase_business_blocks();
        self.phase_suburb();
        // District phases: dense residential outskirts and retail quarter.
        // They must run before street furniture (lamps along new roads) and
        // before tree scattering (so greenery stays out of the built blocks).
        self.phase_slums();
        self.phase_retail();
        self.phase_statues();
        self.phase_street_furniture();
        self.phase_lawn_surroundings();
        self.phase_scatter_trees();
        self.finalize();
        self.plan
    }

    // -----------------------------------------------------------------------
    // Low level helpers
    // -----------------------------------------------------------------------

    #[allow(clippy::too_many_arguments)]
    fn add_road(
        &mut self,
        ax: f32,
        az: f32,
        bx: f32,
        bz: f32,
        width: f32,
        kind: RoadKind,
        sidewalk: f32,
    ) -> usize {
        let spec = RoadSpec {
            a: vec2(ax, az),
            b: vec2(bx, bz),
            width,
            kind,
            sidewalk,
        };
        let band = spec.band();
        self.occ.reserve_rect(band);
        self.road_bands.push(band);
        self.plan.roads.push(spec);
        self.plan.roads.len() - 1
    }

    fn add_path(&mut self, points: Vec<Vec2>, width: f32) {
        self.occ.reserve_ribbon(points.clone(), width * 0.5 + 0.15);
        self.plan.paths.push(PathSpec { points, width });
    }

    fn add_plaza_rect(&mut self, r: Rect, kind: PlazaKind) {
        self.occ.reserve_rect(r);
        self.plan.plazas.push(PlazaSpec::Rect { rect: r, kind });
    }

    fn add_plaza_disc(&mut self, center: Vec2, radius: f32, kind: PlazaKind) {
        self.occ.reserve_circle(center, radius);
        self.plan.plazas.push(PlazaSpec::Disc {
            center,
            radius,
            kind,
        });
    }

    fn add_lamp(&mut self, pos: Vec2, kind: LampKind, casts_light: bool) {
        self.occ.reserve_circle(pos, 0.4);
        self.plan.lamps.push(LampSpec {
            pos,
            kind,
            casts_light,
        });
    }

    fn add_bench(&mut self, pos: Vec2, yaw: f32) {
        self.occ.reserve_circle(pos, 0.85);
        self.plan.benches.push(BenchSpec { pos, yaw });
    }

    fn add_fountain(&mut self, pos: Vec2, radius: f32, tiers: u8) {
        self.occ.reserve_circle(pos, radius + 0.5);
        self.plan
            .fountains
            .push(FountainSpec { pos, radius, tiers });
    }

    fn add_pond(&mut self, pos: Vec2, radius: f32, water_y: f32, depth: f32) {
        self.occ.reserve_circle(pos, radius + 1.5);
        self.plan.ponds.push(PondSpec {
            pos,
            radius,
            water_y,
            depth,
        });
    }

    fn add_bed(&mut self, pos: Vec2, yaw: f32, shape: BedShape, palette: usize, rim: bool) {
        let palette = palette % FLOWER_PALETTES.len();
        match shape {
            BedShape::Rect { w, d } => {
                let (s, c) = yaw.sin_cos();
                let hx = (c.abs() * w + s.abs() * d) * 0.5 + 0.3;
                let hz = (s.abs() * w + c.abs() * d) * 0.5 + 0.3;
                self.occ
                    .reserve_rect(Rect::from_corners(pos - vec2(hx, hz), pos + vec2(hx, hz)));
            }
            BedShape::Round { r } => self.occ.reserve_circle(pos, r + 0.3),
            BedShape::Ring { outer, .. } => self.occ.reserve_circle(pos, outer + 0.3),
        }
        self.plan.flower_beds.push(FlowerBedSpec {
            pos,
            yaw,
            shape,
            palette,
            rim,
        });
    }

    fn add_planter(&mut self, pos: Vec2, r: f32, kind: TreeKind, scale: f32, palette: usize) {
        self.add_bed(pos, 0.0, BedShape::Round { r }, palette, true);
        let variant = self.rng.range_i32(0, tree_variant_count(kind) as i32 - 1) as u8;
        self.add_tree(pos, kind, scale, variant);
    }

    fn add_tree(&mut self, pos: Vec2, kind: TreeKind, scale: f32, variant: u8) {
        self.occ.reserve_circle(pos, 1.2 * scale);
        self.plan.trees.push(TreeSpec {
            pos,
            kind,
            scale,
            variant,
        });
    }

    fn add_tree_checked(
        &mut self,
        pos: Vec2,
        kind: TreeKind,
        scale: f32,
        variant: u8,
        margin: f32,
    ) -> bool {
        if self.occ.is_free(pos, margin) {
            self.add_tree(pos, kind, scale, variant);
            true
        } else {
            false
        }
    }

    fn add_fence(&mut self, a: Vec2, b: Vec2, color: Color) {
        self.plan.fences.push(FenceSegment { a, b, color });
    }

    fn add_hedge(&mut self, a: Vec2, b: Vec2, height: f32, width: f32, color: Color) {
        self.occ.reserve_ribbon(vec![a, b], width * 0.5 + 0.25);
        self.plan.hedges.push(HedgeSpec {
            a,
            b,
            height,
            width,
            color,
        });
    }

    fn add_lawn_bed(&mut self, r: Rect) {
        self.occ.reserve_rect(r);
        self.plan.lawn_beds.push(LawnBedSpec { rect: r });
    }

    fn add_building(&mut self, spec: BuildingSpec, margin: f32) {
        let fp = spec.footprint();
        self.occ.reserve_rect(Rect::from_corners(
            fp.min - Vec2::splat(margin),
            fp.max + Vec2::splat(margin),
        ));
        self.plan.buildings.push(spec);
    }

    fn add_rotunda(&mut self, pos: Vec2, radius: f32) {
        self.occ.reserve_circle(pos, radius + 1.4);
        self.plan.rotundas.push(RotundaSpec { pos, radius });
    }

    fn add_statue(&mut self, pos: Vec2, yaw: f32, kind: StatueKind) {
        self.occ.reserve_circle(pos, 1.6);
        self.plan.statues.push(StatueSpec { pos, yaw, kind });
    }

    fn add_junk(&mut self, pos: Vec2, yaw: f32, kind: JunkKind) {
        let r = match kind {
            JunkKind::Garage => 4.5,
            JunkKind::Dumpster => 1.6,
            JunkKind::Dump => 3.0,
        };
        self.occ.reserve_circle(pos, r);
        let seed = self.rng.range_i32(1, i32::MAX) as u32;
        self.plan.junk.push(JunkSpec {
            pos,
            yaw,
            kind,
            seed,
        });
    }

    /// True if `p` lies inside another road's band (or a bridge), used to keep
    /// street lamps out of junctions.
    fn near_other_band(&self, p: Vec2, skip_road: usize, margin: f32) -> bool {
        for (i, band) in self.road_bands.iter().enumerate() {
            if i == skip_road {
                continue;
            }
            if p.x > band.min.x - margin
                && p.x < band.max.x + margin
                && p.y > band.min.y - margin
                && p.y < band.max.y + margin
            {
                return true;
            }
        }
        for r in &self.bridge_rects {
            if p.x > r.min.x - margin - 1.0
                && p.x < r.max.x + margin + 1.0
                && p.y > r.min.y - margin - 1.0
                && p.y < r.max.y + margin + 1.0
            {
                return true;
            }
        }
        false
    }

    // -----------------------------------------------------------------------
    // Phase: river, promenades and riverside green belt
    // -----------------------------------------------------------------------

    fn phase_nature(&mut self) {
        // River ribbon (water + banks) is reserved first.
        let mut center_pts = Vec::new();
        let mut x = -RIVER_RENDER_X;
        while x <= RIVER_RENDER_X + 0.01 {
            center_pts.push(river_center(x));
            x += 5.0;
        }
        self.occ.reserve_ribbon(center_pts, RIVER_HALF_WIDTH + 0.4);

        // Riverside promenades on both banks, limited to the city's reach.
        for side in [-1.0f32, 1.0f32] {
            let pts = river_bank_polyline(
                -RIVER_CITY_HALF_X,
                RIVER_CITY_HALF_X,
                5.0,
                side,
                PROMENADE_GAP + PROMENADE_WIDTH * 0.5,
            );
            self.add_path(pts, PROMENADE_WIDTH);
        }

        for side in [-1.0f32, 1.0f32] {
            // Lamps on the inner side of the promenade, benches facing the water.
            let mut x = -252.0 + if side < 0.0 { 0.0 } else { 14.0 };
            while x <= 252.0 {
                if !near_bridge(x, 11.0) {
                    let lamp_pos = river_offset_point(x, side * (RIVER_HALF_WIDTH + 3.9));
                    self.add_lamp(lamp_pos, LampKind::Promenade, x.abs() <= 88.0);
                }
                let bx = x + 9.0;
                if bx <= 250.0 && !near_bridge(bx, 10.0) && !near_bridge(x, 11.0) {
                    let bench_pos = river_offset_point(bx, side * (RIVER_HALF_WIDTH + 7.2));
                    let n = river_normal_south(bx);
                    // On the north bank the river lies to the south (+normal) and vice versa.
                    let dir = if side > 0.0 { -n } else { n };
                    self.add_bench(bench_pos, yaw_facing(dir));
                }
                x += 28.0;
            }

            // Row of lush trees just outside the promenade.
            let mut x = -240.0 + if side > 0.0 { 12.0 } else { 0.0 };
            while x <= 246.0 {
                if !near_bridge(x, 10.0) {
                    let p = river_offset_point(x, side * (RIVER_HALF_WIDTH + 10.8));
                    let scale = self.rng.range(0.95, 1.15);
                    let variant = self.rng.range_i32(0, 3) as u8;
                    self.add_tree_checked(p, TreeKind::Lush, scale, variant, 1.6);
                }
                x += 24.0;
            }

            // Flower beds in the lawn strip between promenade and embankment street.
            let mut x = -228.0 + if side > 0.0 { 21.0 } else { 0.0 };
            while x <= 240.0 {
                if !near_bridge(x, 15.0) {
                    let p = river_offset_point(x, side * (RIVER_HALF_WIDTH + 14.3));
                    let t = river_tangent(x);
                    let pal = self.rng.range_i32(0, 5) as usize;
                    self.add_bed(
                        p,
                        yaw_x_along(t),
                        BedShape::Rect { w: 7.4, d: 2.6 },
                        pal,
                        true,
                    );
                }
                x += 46.0;
            }
        }
    }

    // -----------------------------------------------------------------------
    // Phase: road network
    // -----------------------------------------------------------------------

    fn phase_roads(&mut self) {
        // East-west main streets.
        self.add_road(
            CITY_X0 - 4.0,
            EMB_N_Z,
            CITY_X1 + 4.0,
            EMB_N_Z,
            9.0,
            RoadKind::Asphalt,
            3.0,
        );
        self.add_road(
            CITY_X0 - 4.0,
            EMB_S_Z,
            CITY_X1 + 4.0,
            EMB_S_Z,
            9.0,
            RoadKind::Asphalt,
            3.0,
        );
        // Upper Street stops at both sides of the Manor / main square axis.
        self.add_road(
            CITY_X0 - 4.0,
            UPPER_Z,
            -44.0,
            UPPER_Z,
            9.0,
            RoadKind::Asphalt,
            3.5,
        );
        self.add_road(
            44.0,
            UPPER_Z,
            CITY_X1 + 4.0,
            UPPER_Z,
            9.0,
            RoadKind::Asphalt,
            3.5,
        );
        self.add_road(
            CITY_X0 - 4.0,
            SOUTH_PARK_Z,
            CITY_X1 + 4.0,
            SOUTH_PARK_Z,
            9.0,
            RoadKind::Asphalt,
            3.0,
        );

        // West Avenue (split by its bridge).
        let (wz0, wz1) = bridge_span(WEST_AVE_X);
        self.add_road(
            WEST_AVE_X,
            -200.0,
            WEST_AVE_X,
            wz0 + 0.3,
            10.0,
            RoadKind::Asphalt,
            3.5,
        );
        self.add_road(
            WEST_AVE_X,
            wz1 - 0.3,
            WEST_AVE_X,
            200.0,
            10.0,
            RoadKind::Asphalt,
            3.5,
        );

        // East Avenue (split by its bridge).
        let (ez0, ez1) = bridge_span(EAST_AVE_X);
        self.add_road(
            EAST_AVE_X,
            UPPER_Z,
            EAST_AVE_X,
            ez0 + 0.3,
            10.0,
            RoadKind::Asphalt,
            3.5,
        );
        self.add_road(
            EAST_AVE_X,
            ez1 - 0.3,
            EAST_AVE_X,
            200.0,
            10.0,
            RoadKind::Asphalt,
            3.5,
        );

        // Inner streets.
        self.add_road(
            GARDEN_X,
            UPPER_Z,
            GARDEN_X,
            EMB_N_Z,
            8.0,
            RoadKind::Cobble,
            2.5,
        );
        self.add_road(
            MARKET_X,
            UPPER_Z,
            MARKET_X,
            EMB_N_Z,
            10.0,
            RoadKind::Asphalt,
            3.0,
        );
        self.add_road(ROSE_X, UPPER_Z, ROSE_X, EMB_N_Z, 6.0, RoadKind::Cobble, 2.0);
        self.add_road(
            BOUNDARY_X,
            UPPER_Z,
            BOUNDARY_X,
            EMB_N_Z,
            9.0,
            RoadKind::Asphalt,
            2.5,
        );
        self.add_road(
            GARDEN_X,
            EMB_S_Z,
            GARDEN_X,
            SOUTH_PARK_Z,
            8.0,
            RoadKind::Cobble,
            2.5,
        );
        self.add_road(
            LINDEN_X,
            EMB_S_Z,
            LINDEN_X,
            SOUTH_PARK_Z,
            8.0,
            RoadKind::Cobble,
            2.5,
        );
        self.add_road(
            GARDEN_X,
            ORCHARD_Z,
            LINDEN_X,
            ORCHARD_Z,
            6.0,
            RoadKind::Cobble,
            2.0,
        );

        // Rural dirt lanes in the western suburb.
        for lane_z in [-96.0f32, -156.0, 96.0, 156.0] {
            self.add_road(-258.0, lane_z, -168.5, lane_z, 5.0, RoadKind::Dirt, 0.0);
        }

        self.plan.sidewalks = build_sidewalks(&self.plan.roads);
    }

    // -----------------------------------------------------------------------
    // Phase: bridges
    // -----------------------------------------------------------------------

    fn phase_bridges(&mut self) {
        let bridges: [(f32, f32, f32, BridgeKind, &[f32]); 3] = [
            (WEST_AVE_X, 14.0, 10.0, BridgeKind::Stone, &[0.07, 0.93]),
            (0.0, 16.0, 0.0, BridgeKind::Stone, &[0.1, 0.9]),
            (EAST_AVE_X, 15.0, 10.0, BridgeKind::Modern, &[0.07, 0.93]),
        ];
        for (x, width, roadway, kind, fracs) in bridges {
            let (z0, z1) = bridge_span(x);
            let spec = BridgeSpec {
                x,
                z0,
                z1,
                width,
                roadway,
                kind,
            };
            let r = spec.rect();
            self.occ.reserve_rect(r);
            self.bridge_rects.push(r);
            self.plan.bridges.push(spec);
            for &f in fracs {
                let z = z0 + (z1 - z0) * f;
                for s in [-1.0f32, 1.0f32] {
                    let px = x + s * (width * 0.5 - 0.42);
                    self.add_lamp(vec2(px, z), LampKind::Bridge, true);
                }
            }
        }
    }

    // -----------------------------------------------------------------------
    // Phase: main square, fountain, parterres
    // -----------------------------------------------------------------------

    fn phase_main_square(&mut self) {
        let plaza = rect(-40.0, -140.0, 40.0, -82.0);
        self.add_plaza_rect(plaza, PlazaKind::Stone);

        // Grand fountain.
        let fc = vec2(0.0, -100.0);
        self.add_fountain(fc, 8.0, 3);

        // Formal raised parterre lawns flanking the fountain.
        for sx in [-1.0f32, 1.0f32] {
            let lx0 = if sx > 0.0 { 8.0 } else { -32.0 };
            let lawn = rect(lx0, -136.0, lx0 + 24.0, -108.0);
            self.add_lawn_bed(lawn);
            let cx = lx0 + 12.0;
            self.add_bed(
                vec2(cx, -122.0),
                0.0,
                BedShape::Round { r: 3.3 },
                if sx > 0.0 { 0 } else { 2 },
                true,
            );
            for tx in [lx0 + 4.2, lx0 + 19.8] {
                for tz in [-131.8f32, -112.2] {
                    let scale = self.rng.range(0.95, 1.1);
                    let variant = self.rng.range_i32(0, 3) as u8;
                    // Inside a reserved parterre lawn: placed explicitly.
                    self.add_tree(vec2(tx, tz), TreeKind::Lush, scale, variant);
                }
            }
        }

        // Beds at the Manor steps (on the plaza).
        for sx in [-1.0f32, 1.0f32] {
            self.add_bed(
                vec2(sx * 20.0, -138.0),
                0.0,
                BedShape::Rect { w: 8.0, d: 2.2 },
                3,
                true,
            );
        }

        // Benches around the fountain, facing it.
        for k in 0..6 {
            let a = (30.0 + k as f32 * 60.0).to_radians();
            let p = fc + vec2(a.cos(), a.sin()) * 10.9;
            self.add_bench(p, yaw_facing(fc - p));
        }

        // Lamps around the square.
        for sx in [-1.0f32, 1.0f32] {
            for z in [-88.0f32, -108.0, -128.0] {
                self.add_lamp(vec2(sx * 36.0, z), LampKind::Square, true);
            }
            self.add_lamp(vec2(sx * 12.0, -86.0), LampKind::Square, true);
            self.add_lamp(vec2(sx * 20.0, -106.6), LampKind::Square, true);
        }

        // South corner parterres between the square and Embankment Street.
        for sx in [-1.0f32, 1.0f32] {
            let (x0, x1) = if sx > 0.0 {
                (11.0, 38.0)
            } else {
                (-38.0, -11.0)
            };
            let corner = rect(x0, -80.5, x1, -56.5);
            // A formal lawn parterre; trees and beds below stand on it.
            self.add_lawn_bed(corner);
            let cx = (x0 + x1) * 0.5;
            let cz = -68.5;
            self.add_bed(
                vec2(cx, cz),
                0.0,
                BedShape::Round { r: 3.2 },
                if sx > 0.0 { 3 } else { 1 },
                true,
            );
            for tx in [x0 + 4.6, x1 - 4.6] {
                for tz in [-75.0f32, -62.0] {
                    let scale = self.rng.range(0.95, 1.12);
                    let variant = self.rng.range_i32(0, 3) as u8;
                    self.add_tree(vec2(tx, tz), TreeKind::Lush, scale, variant);
                }
            }
            // Benches flanking the central bed, facing it.
            self.add_bench(vec2(cx - 4.7, cz), yaw_facing(vec2(1.0, 0.0)));
            self.add_bench(vec2(cx + 4.7, cz), yaw_facing(vec2(-1.0, 0.0)));
            // Lamps at the southern corners of the parterre.
            self.add_lamp(vec2(x0 + 1.3, -57.8), LampKind::Square, true);
            self.add_lamp(vec2(x1 - 1.3, -57.8), LampKind::Square, true);
        }
    }

    // -----------------------------------------------------------------------
    // Phase: central pedestrian boulevard
    // -----------------------------------------------------------------------

    fn phase_boulevard(&mut self) {
        self.add_path(vec![vec2(0.0, -82.0), vec2(0.0, -20.3)], 14.0);

        // Central flower beds.
        let bed_zs = [-74.5f32, -64.0, -35.0, -25.5];
        for (i, &z) in bed_zs.iter().enumerate() {
            self.add_bed(
                vec2(0.0, z),
                0.0,
                BedShape::Rect { w: 2.4, d: 7.2 },
                [0, 1, 5, 3][i],
                true,
            );
        }

        // Trees in two rows (only on the grass-free segments around the crossing).
        for sx in [-1.0f32, 1.0f32] {
            for z in [-78.0f32, -68.2, -36.8, -27.2] {
                let scale = self.rng.range(1.0, 1.12);
                let variant = self.rng.range_i32(0, 3) as u8;
                // Trees stand on the boulevard itself, so they are placed explicitly.
                self.add_tree(vec2(sx * 5.05, z), TreeKind::Lush, scale, variant);
            }
            // Benches beside the beds, facing the flowers.
            let dir = vec2(-sx, 0.0);
            self.add_bench(vec2(sx * 3.35, -74.5), yaw_facing(dir));
            self.add_bench(vec2(sx * 3.35, -35.0), yaw_facing(dir));
        }

        // Lamps along the centre line between the beds.
        for z in [-80.3f32, -69.3, -59.6, -39.6, -30.2, -21.2] {
            self.add_lamp(vec2(0.0, z), LampKind::Boulevard, true);
        }
    }

    // -----------------------------------------------------------------------
    // Phase: Mayor's Manor garden (behind the Manor, north of the square)
    // -----------------------------------------------------------------------

    fn phase_manor_garden(&mut self) {
        let garden = rect(-60.0, -196.0, 60.0, -160.0);
        self.occ.reserve_rect(garden);

        // Paths.
        self.add_path(vec![vec2(0.0, -159.9), vec2(0.0, -195.8)], 5.0);
        self.add_path(vec![vec2(-59.7, -180.0), vec2(59.7, -180.0)], 4.2);
        let ring: Vec<Vec2> = (0..=40)
            .map(|i| {
                let a = i as f32 / 40.0 * TAU;
                vec2(8.3 * a.cos(), -180.0 + 8.3 * a.sin())
            })
            .collect();
        self.add_path(ring, 3.2);

        // Rotunda (gazebo) with flower ring.
        self.add_rotunda(vec2(0.0, -180.0), 4.3);
        self.add_bed(
            vec2(0.0, -180.0),
            0.0,
            BedShape::Ring {
                inner: 5.75,
                outer: 6.6,
            },
            1,
            false,
        );

        // Parterre lawns with oval beds and trees (3 parterres + 1 pond in the NW corner).
        let palettes = [0usize, 3, 1, 2];
        let mut pi = 0;
        for sx in [-1.0f32, 1.0f32] {
            for (z0, z1) in [(-194.0f32, -185.0f32), (-175.0, -163.0)] {
                // Skip the NW parterre (sx=-1, z0=-194): place the pond there instead.
                if sx < 0.0 && z0 < -190.0 {
                    continue;
                }
                let (x0, x1) = if sx > 0.0 {
                    (14.0, 52.0)
                } else {
                    (-52.0, -14.0)
                };
                let lawn = rect(x0, z0, x1, z1);
                self.occ.reserve_rect(lawn);
                let cx = (x0 + x1) * 0.5;
                let cz = (z0 + z1) * 0.5;
                self.add_bed(
                    vec2(cx, cz),
                    0.0,
                    BedShape::Rect { w: 12.0, d: 3.4 },
                    palettes[pi % 4],
                    true,
                );
                pi += 1;
                for tx in [x0 + 2.6, x1 - 2.6] {
                    let scale = self.rng.range(1.0, 1.15);
                    let variant = self.rng.range_i32(0, 3) as u8;
                    let jitter = self.rng.range(-1.2, 1.2);
                    self.add_tree(vec2(tx, cz + jitter), TreeKind::Lush, scale, variant);
                }
            }
        }

        // Pond in the NW parterre spot (replaces one lawn).
        // Center of the skipped parterre: x ∈ [-52, -14], z ∈ [-194, -185].
        // Raised pond: stone banks hold water above ground level (y=0).
        let pond_center = vec2(-33.0, -189.5);
        let pond_radius = 4.5;
        self.add_pond(pond_center, pond_radius, 0.35, 1.2);

        // Waterfront promenade around the pond: ring path, benches, lamps, railings.
        let prom_radius = pond_radius + 3.2; // outside the stone rim (r+0.65)
        let ring: Vec<Vec2> = (0..=48)
            .map(|i| {
                let a = i as f32 / 48.0 * TAU;
                pond_center + vec2(prom_radius * a.cos(), prom_radius * a.sin())
            })
            .collect();
        self.add_path(ring, 2.8);

        // Benches facing the water (4 around the ring).
        for i in 0..4 {
            let a = i as f32 / 4.0 * TAU + 0.4;
            let bp =
                pond_center + vec2((pond_radius + 1.8) * a.cos(), (pond_radius + 1.8) * a.sin());
            let dir = (pond_center - bp).normalize();
            self.add_bench(bp, yaw_facing(dir));
        }

        // Garden lamps around the promenade.
        for i in 0..4 {
            let a = i as f32 / 4.0 * TAU + 0.4 + TAU / 8.0;
            let lp =
                pond_center + vec2((prom_radius + 1.2) * a.cos(), (prom_radius + 1.2) * a.sin());
            self.add_lamp(lp, LampKind::Garden, true);
        }

        // Low stone railings at the water's edge (8 segments around the rim).
        for i in 0..8 {
            let a0 = i as f32 / 8.0 * TAU;
            let a1 = (i + 1) as f32 / 8.0 * TAU;
            let r0 = pond_radius + 0.9;
            let p0 = pond_center + vec2(r0 * a0.cos(), r0 * a0.sin());
            let p1 = pond_center + vec2(r0 * a1.cos(), r0 * a1.sin());
            self.add_hedge(p0, p1, 0.35, 0.55, hex(0x9a8a76));
        }

        // Lamps & benches.
        for sx in [-1.0f32, 1.0f32] {
            self.add_lamp(vec2(sx * 3.15, -165.0), LampKind::Garden, true);
            self.add_lamp(vec2(sx * 3.15, -191.0), LampKind::Garden, true);
            self.add_lamp(vec2(sx * 30.0, -177.2), LampKind::Garden, true);
        }
        self.add_bench(vec2(11.6, -180.0), yaw_facing(vec2(-1.0, 0.0)));
        self.add_bench(vec2(-11.6, -180.0), yaw_facing(vec2(1.0, 0.0)));
        self.add_bench(vec2(-33.0, -178.3), yaw_facing(vec2(0.0, 1.0)));
        self.add_bench(vec2(33.0, -178.3), yaw_facing(vec2(0.0, 1.0)));

        // Clipped hedges around the garden perimeter (with a gap at the centre path).
        for sx in [-1.0f32, 1.0f32] {
            let (a, b) = if sx > 0.0 { (3.4, 58.6) } else { (-58.6, -3.4) };
            self.add_hedge(vec2(a, -195.6), vec2(b, -195.6), 1.15, 0.9, HEDGE);
            self.add_hedge(vec2(a, -160.5), vec2(b, -160.5), 1.15, 0.9, HEDGE);
            self.add_hedge(
                vec2(sx * 59.6, -194.0),
                vec2(sx * 59.6, -161.2),
                1.15,
                0.9,
                HEDGE,
            );
        }
    }

    // -----------------------------------------------------------------------
    // Phase: Central Park (south-west)
    // -----------------------------------------------------------------------

    fn phase_central_park(&mut self) {
        let c = vec2(-112.0, 92.0);
        let block = rect(-151.5, 55.5, -72.5, 128.5);

        self.add_plaza_disc(c, 13.6, PlazaKind::Park);
        self.add_fountain(c, 5.2, 2);
        self.add_bed(
            c,
            0.0,
            BedShape::Ring {
                inner: 5.8,
                outer: 6.9,
            },
            4,
            false,
        );

        // Ring path.
        let ring: Vec<Vec2> = (0..=48)
            .map(|i| {
                let a = i as f32 / 48.0 * TAU;
                c + vec2(15.5 * a.cos(), 15.5 * a.sin())
            })
            .collect();
        self.add_path(ring, 4.2);

        // Radial paths to the park edges.
        self.add_path(vec![vec2(c.x, 55.7), vec2(c.x, c.y - 15.5)], 4.2);
        self.add_path(vec![vec2(c.x, c.y + 15.5), vec2(c.x, 128.3)], 4.2);
        self.add_path(vec![vec2(-151.3, c.y), vec2(c.x - 15.5, c.y)], 4.2);
        self.add_path(vec![vec2(c.x + 15.5, c.y), vec2(-72.7, c.y)], 4.2);

        // Oval beds in the four quadrants, long axis tangential.
        for k in 0..4 {
            let a = (45.0 + k as f32 * 90.0).to_radians();
            let radial = vec2(a.cos(), a.sin());
            let p = c + radial * 30.0;
            let tangent = vec2(-a.sin(), a.cos());
            self.add_bed(
                p,
                yaw_x_along(tangent),
                BedShape::Rect { w: 9.0, d: 5.6 },
                [0, 2, 3, 1][k],
                true,
            );
        }

        // Lamps on the ring and along the radial paths.
        for k in 0..8 {
            let a = (22.5 + k as f32 * 45.0).to_radians();
            self.add_lamp(
                c + vec2(19.6 * a.cos(), 19.6 * a.sin()),
                LampKind::Park,
                true,
            );
        }
        for d in [
            vec2(0.0, -30.0),
            vec2(0.0, 30.0),
            vec2(-30.0, 0.0),
            vec2(30.0, 0.0),
        ] {
            self.add_lamp(c + d, LampKind::Park, true);
        }

        // Benches on the plaza facing the fountain.
        for k in 0..4 {
            let a = (45.0 + k as f32 * 90.0).to_radians();
            let p = c + vec2(11.7 * a.cos(), 11.7 * a.sin());
            self.add_bench(p, yaw_facing(c - p));
        }

        // Ring of trees just outside the circular path.
        for k in 0..8 {
            let a = (22.5 + k as f32 * 45.0).to_radians();
            let p = c + vec2(24.5 * a.cos(), 24.5 * a.sin());
            let kind = if k % 3 == 1 {
                TreeKind::Poplar
            } else {
                TreeKind::Lush
            };
            let scale = self.rng.range(1.0, 1.2);
            let variant = self.rng.range_i32(0, tree_variant_count(kind) as i32 - 1) as u8;
            self.add_tree_checked(p, kind, scale, variant, 1.6);
        }
        let _ = block;
    }

    // -----------------------------------------------------------------------
    // Phase: East Park (south-east)
    // -----------------------------------------------------------------------

    fn phase_east_park(&mut self) {
        let c = vec2(156.75, 92.0);
        self.add_plaza_disc(c, 10.0, PlazaKind::Park);
        self.add_fountain(c, 3.9, 2);

        let ring: Vec<Vec2> = (0..=36)
            .map(|i| {
                let a = i as f32 / 36.0 * TAU;
                c + vec2(12.2 * a.cos(), 12.2 * a.sin())
            })
            .collect();
        self.add_path(ring, 3.4);

        self.add_path(vec![vec2(c.x, 55.7), vec2(c.x, c.y - 12.2)], 3.6);
        self.add_path(vec![vec2(c.x, c.y + 12.2), vec2(c.x, 128.3)], 3.6);
        self.add_path(vec![vec2(136.7, c.y), vec2(c.x - 12.2, c.y)], 3.6);
        self.add_path(vec![vec2(c.x + 12.2, c.y), vec2(176.8, c.y)], 3.6);

        // Circle beds in the quadrants.
        for k in 0..4 {
            let a = (45.0 + k as f32 * 90.0).to_radians();
            let p = c + vec2(25.0 * a.cos(), 25.0 * a.sin());
            self.add_bed(p, 0.0, BedShape::Round { r: 2.6 }, [2, 0, 5, 1][k], true);
        }

        for k in 0..4 {
            let a = (45.0 + k as f32 * 90.0).to_radians();
            let p = c + vec2(8.6 * a.cos(), 8.6 * a.sin());
            self.add_bench(p, yaw_facing(c - p));
            let pl = c + vec2(16.6 * a.cos(), 16.6 * a.sin());
            self.add_lamp(pl, LampKind::Park, true);
        }
        self.add_lamp(vec2(c.x, c.y - 26.0), LampKind::Park, true);
        self.add_lamp(vec2(c.x, c.y + 26.0), LampKind::Park, true);

        // Ring of trees.
        for k in 0..8 {
            let a = (22.5 + k as f32 * 45.0).to_radians();
            let p = c + vec2(20.8 * a.cos(), 20.8 * a.sin());
            let kind = if k % 4 == 2 {
                TreeKind::Poplar
            } else {
                TreeKind::Lush
            };
            let scale = self.rng.range(0.92, 1.1);
            let variant = self.rng.range_i32(0, tree_variant_count(kind) as i32 - 1) as u8;
            self.add_tree_checked(p, kind, scale, variant, 1.5);
        }
    }

    // -----------------------------------------------------------------------
    // Phase: landmarks (Manor, City Hall, Theater)
    // -----------------------------------------------------------------------

    fn phase_landmarks(&mut self) {
        // Mayor's Manor (facing south toward the square).
        let manor = BuildingSpec {
            pos: vec2(0.0, -151.0),
            facing: Facing::South,
            width: 42.0,
            depth: 14.0,
            floors: 3,
            style: BuildingStyle::Manor,
            wall: hex(0xEAD8B2),
            roof: hex(0x5E8F7A),
            accent: WHITE_TRIM,
            seed: 11,
        };
        self.add_building(manor, 0.4);
        // Forecourt paving between the Manor steps and the square.
        self.add_path(vec![vec2(0.0, -144.0), vec2(0.0, -139.0)], 18.0);

        // City Hall on the west side of the square, facing east.
        let city_hall = BuildingSpec {
            pos: vec2(-48.3, -110.0),
            facing: Facing::East,
            width: 36.0,
            depth: 16.0,
            floors: 3,
            style: BuildingStyle::CivicHall,
            wall: hex(0xEFE7D6),
            roof: hex(0x56777E),
            accent: WHITE_TRIM,
            seed: 12,
        };
        self.add_building(city_hall, 0.4);

        // Theater on the east side of the square, facing west.
        let theater = BuildingSpec {
            pos: vec2(47.8, -110.0),
            facing: Facing::West,
            width: 32.0,
            depth: 15.4,
            floors: 3,
            style: BuildingStyle::CivicTheater,
            wall: hex(0xE9CDAE),
            roof: hex(0x7A4636),
            accent: WHITE_TRIM,
            seed: 13,
        };
        self.add_building(theater, 0.4);
    }

    // -----------------------------------------------------------------------
    // Phase: historic townhouse blocks
    // -----------------------------------------------------------------------

    fn phase_historic_blocks(&mut self) {
        const WALLS: [u32; 10] = [
            0xF2E3C2, 0xE9C9A0, 0xE3B778, 0xB9CDB0, 0xD9A8A0, 0xAFCFE0, 0xD98F6A, 0xF5F0E6,
            0xE6D28A, 0xC7B6D9,
        ];
        const ROOFS: [u32; 5] = [0xB5533C, 0x8C4A3A, 0x4F5D6B, 0x5C4636, 0x3F5A57];

        let std_opts = || RowOpts {
            min_w: 10.5,
            max_w: 15.5,
            floors_min: 2,
            floors_max: 4,
            depth: 12.0,
            gap: 0.0,
        };

        // H1a: between West Avenue and Rose Lane.
        let h1a = rect(-151.5, -132.0, -114.0, -59.5);
        for side in [Facing::North, Facing::South] {
            self.fill_row(h1a, side, 0.0, 0.0, &std_opts(), &WALLS, &ROOFS);
        }
        for side in [Facing::East, Facing::West] {
            self.fill_row(h1a, side, 12.0, 12.0, &std_opts(), &WALLS, &ROOFS);
        }
        self.courtyards.push(rect(
            h1a.min.x + 12.0,
            h1a.min.y + 12.0,
            h1a.max.x - 12.0,
            h1a.max.y - 12.0,
        ));

        // H1b: between Rose Lane and Garden Street.
        let h1b = rect(-104.0, -132.0, -72.5, -59.5);
        for side in [Facing::North, Facing::South] {
            self.fill_row(h1b, side, 0.0, 0.0, &std_opts(), &WALLS, &ROOFS);
        }
        for side in [Facing::East, Facing::West] {
            self.fill_row(h1b, side, 12.0, 12.0, &std_opts(), &WALLS, &ROOFS);
        }
        self.courtyards.push(rect(
            h1b.min.x + 12.0,
            h1b.min.y + 12.0,
            h1b.max.x - 12.0,
            h1b.max.y - 12.0,
        ));

        // H2: row facing the main square (east).
        let h2 = rect(-52.0, -128.5, -40.0, -88.5);
        let h2_opts = RowOpts {
            min_w: 10.5,
            max_w: 14.5,
            floors_min: 2,
            floors_max: 4,
            depth: 12.0,
            gap: 0.0,
        };
        self.fill_row(h2, Facing::East, 0.0, 0.0, &h2_opts, &WALLS, &ROOFS);

        // S2: south bank block between Embankment St and Orchard Lane.
        let s2 = rect(-59.5, 55.5, 49.5, 87.0);
        let s_opts = RowOpts {
            min_w: 12.0,
            max_w: 17.0,
            floors_min: 2,
            floors_max: 4,
            depth: 12.0,
            gap: 0.0,
        };
        for side in [Facing::North, Facing::South] {
            self.fill_row(s2, side, 0.0, 0.0, &s_opts, &WALLS, &ROOFS);
        }
        self.courtyards
            .push(rect(s2.min.x, s2.min.y + 12.0, s2.max.x, s2.max.y - 12.0));

        // S3: block between Orchard Lane and South Park Road.
        let s3 = rect(-59.5, 97.0, 49.5, 128.5);
        for side in [Facing::North, Facing::South] {
            self.fill_row(s3, side, 0.0, 0.0, &s_opts, &WALLS, &ROOFS);
        }
        self.courtyards
            .push(rect(s3.min.x, s3.min.y + 12.0, s3.max.x, s3.max.y - 12.0));

        // S4: block between Linden Street and East Avenue.
        let s4 = rect(62.5, 55.5, 119.5, 128.5);
        let s4_opts = RowOpts {
            min_w: 11.0,
            max_w: 16.0,
            floors_min: 2,
            floors_max: 4,
            depth: 12.0,
            gap: 0.0,
        };
        for side in [Facing::North, Facing::South] {
            self.fill_row(s4, side, 0.0, 0.0, &s4_opts, &WALLS, &ROOFS);
        }
        for side in [Facing::East, Facing::West] {
            self.fill_row(s4, side, 12.0, 12.0, &s4_opts, &WALLS, &ROOFS);
        }
        self.courtyards.push(rect(
            s4.min.x + 12.0,
            s4.min.y + 12.0,
            s4.max.x - 12.0,
            s4.max.y - 12.0,
        ));
    }

    /// Fill one side of a block with a contiguous row of townhouses facing outward.
    #[allow(clippy::too_many_arguments)]
    fn fill_row(
        &mut self,
        block: Rect,
        side: Facing,
        trim_start: f32,
        trim_end: f32,
        opts: &RowOpts,
        walls: &[u32],
        roofs: &[u32],
    ) {
        let (start, end) = match side {
            Facing::South | Facing::North => (block.min.x + trim_start, block.max.x - trim_end),
            Facing::East | Facing::West => (block.min.y + trim_start, block.max.y - trim_end),
        };
        let mut cursor = start;
        let mut guard = 0;
        while cursor < end - 0.5 && guard < 64 {
            guard += 1;
            let remaining = end - cursor;
            if remaining < opts.min_w * 0.72 {
                break;
            }
            let mut w = self.rng.range(opts.min_w, opts.max_w);
            if remaining - w < opts.min_w * 0.8 {
                w = remaining;
            }
            w = w.min(remaining);
            let center_along = cursor + w * 0.5;
            let floors = self
                .rng
                .range_i32(opts.floors_min as i32, opts.floors_max as i32)
                as u32;
            let wall = hex(*self.rng.pick(walls));
            let roof = hex(*self.rng.pick(roofs));
            let accent = if self.rng.chance(0.72) {
                WHITE_TRIM
            } else {
                STONE_TRIM
            };
            let seed = self.rng.range_i32(1, i32::MAX) as u32;
            let depth = opts.depth;
            let pos = match side {
                Facing::South => vec2(center_along, block.max.y - depth * 0.5),
                Facing::North => vec2(center_along, block.min.y + depth * 0.5),
                Facing::East => vec2(block.max.x - depth * 0.5, center_along),
                Facing::West => vec2(block.min.x + depth * 0.5, center_along),
            };
            self.add_building(
                BuildingSpec {
                    pos,
                    facing: side,
                    width: w,
                    depth,
                    floors,
                    style: BuildingStyle::Historic,
                    wall,
                    roof,
                    accent,
                    seed,
                },
                0.35,
            );
            cursor += w + opts.gap;
        }
    }

    // -----------------------------------------------------------------------
    // Phase: business district with glass towers and neon
    // -----------------------------------------------------------------------

    fn phase_business_blocks(&mut self) {
        // Modern paved plazas under the tower blocks.
        let b1 = rect(72.0, -132.0, 119.5, -59.5);
        let b2 = rect(136.5, -132.0, 177.0, -59.5);
        self.add_plaza_rect(b1, PlazaKind::Concrete);
        self.add_plaza_rect(b2, PlazaKind::Concrete);

        let towers: [(f32, f32, f32, f32, u32, u32); 6] = [
            (83.9, -78.0, 18.0, 19.0, 8, 0x4A5560),
            (107.6, -78.0, 18.0, 19.0, 12, 0x6E7680),
            (83.9, -113.5, 18.0, 20.0, 10, 0x55606B),
            (107.6, -113.5, 18.0, 20.0, 16, 0x3E4A56),
            (156.75, -78.0, 19.0, 19.0, 9, 0x6B6E76),
            (156.75, -113.5, 19.0, 20.0, 14, 0x4C5562),
        ];
        for (i, (x, z, w, d, floors, wall)) in towers.into_iter().enumerate() {
            let spec = BuildingSpec {
                pos: vec2(x, z),
                facing: Facing::South,
                width: w,
                depth: d,
                floors,
                style: BuildingStyle::Tower,
                wall: hex(wall),
                roof: hex(0x2B323B),
                accent: hex(0xA9B4BF),
                seed: 100 + i as u32,
            };
            self.add_building(spec, 0.5);
        }

        // B1: long central planter with two trees, and round planters on the forecourts.
        self.add_bed(
            vec2(95.75, -95.5),
            0.0,
            BedShape::Rect { w: 2.8, d: 9.2 },
            5,
            true,
        );
        for (i, z) in [-99.4f32, -91.6].into_iter().enumerate() {
            self.add_tree(vec2(95.75, z), TreeKind::Lush, 1.0, i as u8);
        }
        for (i, (x, z)) in [
            (80.0f32, -64.4f32),
            (95.75, -64.2),
            (111.0, -64.4),
            (80.0, -128.0),
            (95.75, -128.0),
            (111.0, -128.0),
        ]
        .into_iter()
        .enumerate()
        {
            self.add_planter(
                vec2(x, z),
                1.7,
                if i % 2 == 0 {
                    TreeKind::Poplar
                } else {
                    TreeKind::Lush
                },
                0.95,
                5,
            );
        }

        // B2: small modern fountain in the plaza gap, benches, planters.
        self.add_fountain(vec2(156.75, -95.5), 3.2, 2);
        self.add_bench(vec2(150.2, -95.5), yaw_facing(vec2(1.0, 0.0)));
        self.add_bench(vec2(163.3, -95.5), yaw_facing(vec2(-1.0, 0.0)));
        for (i, (x, z)) in [
            (149.8f32, -100.3f32),
            (163.7, -100.3),
            (149.8, -90.7),
            (163.7, -90.7),
        ]
        .into_iter()
        .enumerate()
        {
            self.add_planter(
                vec2(x, z),
                1.5,
                if i % 2 == 0 {
                    TreeKind::Lush
                } else {
                    TreeKind::Fruit
                },
                0.92,
                5,
            );
        }
        for (i, (x, z)) in [
            (146.6f32, -64.3f32),
            (156.75, -64.1),
            (166.9, -64.3),
            (146.6, -127.6),
            (166.9, -127.6),
        ]
        .into_iter()
        .enumerate()
        {
            self.add_planter(
                vec2(x, z),
                1.7,
                if i % 2 == 1 {
                    TreeKind::Poplar
                } else {
                    TreeKind::Lush
                },
                0.95,
                5,
            );
        }

        // Modern tall lamps around the towers' plazas (white light in `props`).
        for (x, z) in [
            (78.0f32, -61.8f32),
            (113.5, -61.8),
            (78.0, -129.8),
            (113.5, -129.8),
            (140.0, -61.8),
            (172.0, -61.8),
            (140.0, -129.8),
            (172.0, -129.8),
        ] {
            self.add_lamp(vec2(x, z), LampKind::Business, true);
        }
    }

    // -----------------------------------------------------------------------
    // Phase: rural suburb (cottages along dirt lanes)
    // -----------------------------------------------------------------------

    fn phase_suburb(&mut self) {
        const WALLS: [u32; 8] = [
            0xF3E7D0, 0xF6F2E8, 0xF0DDA8, 0xC9DDE6, 0xCFE0C4, 0xF1CDB4, 0xC9795B, 0xEAD9C2,
        ];
        const ROOFS: [u32; 6] = [0xB5533C, 0x8C4A3A, 0x4F5D6B, 0x5C4636, 0x3F5A57, 0xA34A3C];
        const ACCENTS: [u32; 5] = [0x4F7A5A, 0x3F5C7A, 0x8C3F3F, 0x6B4A32, 0xF2EFE6];
        const FENCES: [u32; 4] = [0xF2EFE6, 0xE8DCC3, 0x9DB89A, 0xD9CFBB];

        let lanes = [-96.0f32, -156.0, 96.0, 156.0];
        for lane_z in lanes {
            for row_side in [-1.0f32, 1.0f32] {
                for i in 0..5 {
                    let lot_cx = -249.25 + i as f32 * 17.5;
                    let base_z = lane_z + row_side * 3.3;
                    let house_front_z = base_z + row_side * 5.5;
                    let z_min = base_z.min(base_z + row_side * 24.0);
                    let z_max = base_z.max(base_z + row_side * 24.0);
                    let lot = rect(lot_cx - 8.25, z_min, lot_cx + 8.25, z_max);
                    let facing = if row_side > 0.0 {
                        Facing::North
                    } else {
                        Facing::South
                    };

                    let w = self.rng.range(9.4, 11.2);
                    let d = self.rng.range(7.4, 8.8);
                    let floors = if self.rng.chance(0.42) { 2 } else { 1 };
                    let wall = hex(*self.rng.pick(&WALLS));
                    let roof = hex(*self.rng.pick(&ROOFS));
                    let accent = hex(*self.rng.pick(&ACCENTS));
                    let seed = self.rng.range_i32(1, i32::MAX) as u32;
                    let house_center = vec2(lot_cx, house_front_z + row_side * d * 0.5);

                    self.add_building(
                        BuildingSpec {
                            pos: house_center,
                            facing,
                            width: w,
                            depth: d,
                            floors,
                            style: BuildingStyle::Cottage,
                            wall,
                            roof,
                            accent,
                            seed,
                        },
                        0.5,
                    );
                    // Reserve the whole lot so scattered trees stay outside the fences.
                    self.occ.reserve_rect(lot);

                    // Straight front path from the gate to the door.
                    self.add_path(
                        vec![
                            vec2(lot_cx, base_z + row_side * 0.15),
                            vec2(lot_cx, house_front_z + row_side * 0.05),
                        ],
                        1.4,
                    );

                    // Picket fence with a front gate.
                    let fc = hex(*self.rng.pick(&FENCES));
                    let fx0 = lot_cx - 8.2;
                    let fx1 = lot_cx + 8.2;
                    let fz_front = base_z;
                    let fz_back = base_z + row_side * 24.0;
                    self.add_fence(vec2(fx0, fz_front), vec2(lot_cx - 1.35, fz_front), fc);
                    self.add_fence(vec2(lot_cx + 1.35, fz_front), vec2(fx1, fz_front), fc);
                    self.add_fence(vec2(fx0, fz_front), vec2(fx0, fz_back), fc);
                    self.add_fence(vec2(fx1, fz_front), vec2(fx1, fz_back), fc);
                    self.add_fence(vec2(fx0, fz_back), vec2(fx1, fz_back), fc);

                    // Front garden beds.
                    let pal = self.rng.range_i32(0, 5) as usize;
                    self.add_bed(
                        vec2(lot_cx - 4.9, base_z + row_side * 4.5),
                        0.0,
                        BedShape::Rect { w: 3.4, d: 1.6 },
                        pal,
                        true,
                    );
                    self.add_bed(
                        vec2(lot_cx + 4.9, base_z + row_side * 4.5),
                        0.0,
                        BedShape::Rect { w: 3.4, d: 1.6 },
                        (pal + 2) % 6,
                        true,
                    );
                    // Backyard flower / vegetable patch.
                    let bx = lot_cx + self.rng.range(-3.0, 3.0);
                    self.add_bed(
                        vec2(bx, base_z + row_side * (6.0 + d + 3.4)),
                        0.0,
                        BedShape::Rect { w: 3.6, d: 2.4 },
                        (pal + 1) % 6,
                        false,
                    );

                    // Yard trees.
                    let t1 = vec2(
                        lot_cx - 5.6 + self.rng.range(-0.4, 0.4),
                        base_z + row_side * (6.0 + d + 4.9 + self.rng.range(-0.4, 0.8)),
                    );
                    let kind1 = if self.rng.chance(0.6) {
                        TreeKind::Fruit
                    } else {
                        TreeKind::Lush
                    };
                    let s1 = self.rng.range(0.85, 1.08);
                    let v1 = self.rng.range_i32(0, tree_variant_count(kind1) as i32 - 1) as u8;
                    self.add_tree(t1, kind1, s1, v1);
                    if self.rng.chance(0.75) {
                        let t2 = vec2(
                            lot_cx + 5.6 + self.rng.range(-0.4, 0.4),
                            base_z + row_side * (6.0 + d + 3.4 + self.rng.range(-0.4, 0.8)),
                        );
                        let kind2 = if self.rng.chance(0.5) {
                            TreeKind::Lush
                        } else {
                            TreeKind::Fruit
                        };
                        let s2 = self.rng.range(0.78, 0.98);
                        let v2 = self.rng.range_i32(0, tree_variant_count(kind2) as i32 - 1) as u8;
                        self.add_tree(t2, kind2, s2, v2);
                    }
                    // Bush by the fence.
                    let bush_x = lot_cx + if self.rng.chance(0.5) { -6.9 } else { 6.9 };
                    let bush_s = self.rng.range(0.85, 1.15);
                    let bush_v = self.rng.range_i32(0, 1) as u8;
                    self.add_tree(
                        vec2(bush_x, base_z + row_side * 2.2),
                        TreeKind::Bush,
                        bush_s,
                        bush_v,
                    );
                }
            }
        }
    }

    // -----------------------------------------------------------------------
    // Phase: slum district («муравейники») — dense panel blocks on the south strip
    // -----------------------------------------------------------------------

    fn phase_slums(&mut self) {
        // Bad dirt lanes of the dense residential outskirts (south strip of the plateau).
        const SLUM_X0: f32 = -164.0;
        const SLUM_X1: f32 = 114.0;
        // Segments between the north-south alleys (alleys at x = -105, -35, 35, 95).
        const SEGMENTS: &[(f32, f32)] = &[
            (SLUM_X0, -110.0),
            (-100.0, -40.0),
            (-30.0, 30.0),
            (40.0, 90.0),
            (100.0, SLUM_X1),
        ];
        self.add_road(SLUM_X0, 170.0, SLUM_X1, 170.0, 7.0, RoadKind::Dirt, 0.0);
        self.add_road(SLUM_X0, 225.0, SLUM_X1, 225.0, 6.0, RoadKind::Dirt, 0.0);
        for cx in [-105.0f32, -35.0, 35.0, 95.0] {
            self.add_road(cx, 143.0, cx, 245.0, 6.0, RoadKind::Dirt, 0.0);
        }

        // Drab palette: dirty greys, beige, faded panels.
        const WALLS: [u32; 8] = [
            0x9a978e, 0xa8a294, 0x8f8d86, 0xb0a898, 0x97938a, 0xa39c8e, 0x8a8780, 0xb5ad9c,
        ];
        const ROOFS: [u32; 4] = [0x4a4a48, 0x55524c, 0x3f3f3d, 0x5c5850];

        // Four rows of tall panel blocks facing the lanes (footprint centres).
        let rows: [(f32, Facing); 4] = [
            (159.0, Facing::South), // north of lane z=170
            (181.0, Facing::North), // south of lane z=170
            (214.5, Facing::South), // north of lane z=225
            (235.5, Facing::North), // south of lane z=225
        ];
        for (z, facing) in rows {
            for &(sx0, sx1) in SEGMENTS {
                self.fill_slum_row(z, facing, sx0, sx1, &WALLS, &ROOFS);
            }
        }

        // Courtyard junk between the rows and along the north strip:
        // rusty garages, dumpsters and garbage heaps.
        for &(sx0, sx1) in SEGMENTS {
            let mut x = sx0 + 4.0;
            while x < sx1 - 4.0 {
                let roll = self.rng.unit();
                let kind = if roll < 0.45 {
                    JunkKind::Garage
                } else if roll < 0.75 {
                    JunkKind::Dumpster
                } else {
                    JunkKind::Dump
                };
                // Alternate between the central courtyard and the north strip.
                let z = if self.rng.chance(0.6) {
                    self.rng.range(191.0, 205.0)
                } else {
                    self.rng.range(145.5, 150.5)
                };
                let yaw = self.rng.range(0.0, TAU);
                self.add_junk(vec2(x, z), yaw, kind);
                x += self.rng.range(6.0, 11.0);
            }
        }
        // Junk lined along both sides of the north-south alleys.
        for cx in [-105.0f32, -35.0, 35.0, 95.0] {
            for side in [-1.0f32, 1.0] {
                let mut z = 152.0;
                while z < 240.0 {
                    let roll = self.rng.unit();
                    let kind = if roll < 0.5 {
                        JunkKind::Garage
                    } else if roll < 0.8 {
                        JunkKind::Dumpster
                    } else {
                        JunkKind::Dump
                    };
                    let yaw = if side > 0.0 { FRAC_PI_2 } else { -FRAC_PI_2 };
                    self.add_junk(vec2(cx + side * 5.2, z), yaw, kind);
                    z += self.rng.range(13.0, 21.0);
                }
            }
        }
    }

    /// Fill one row of the slum district with contiguous panel blocks.
    fn fill_slum_row(
        &mut self,
        z: f32,
        facing: Facing,
        x0: f32,
        x1: f32,
        walls: &[u32],
        roofs: &[u32],
    ) {
        const DEPTH: f32 = 13.0;
        let mut cursor = x0 + 2.0;
        let mut guard = 0;
        while cursor < x1 - 14.0 && guard < 32 {
            guard += 1;
            let mut w = self.rng.range(20.0, 32.0);
            if cursor + w > x1 - 2.0 {
                w = x1 - 2.0 - cursor;
            }
            if w < 15.0 {
                break;
            }
            let floors = self.rng.range_i32(9, 12) as u32;
            let wall = hex(*self.rng.pick(walls));
            let roof = hex(*self.rng.pick(roofs));
            let seed = self.rng.range_i32(1, i32::MAX) as u32;
            self.add_building(
                BuildingSpec {
                    pos: vec2(cursor + w * 0.5, z),
                    facing,
                    width: w,
                    depth: DEPTH,
                    floors,
                    style: BuildingStyle::PanelBlock,
                    wall,
                    roof,
                    accent: shade(wall, 0.78),
                    seed,
                },
                0.3,
            );
            cursor += w + self.rng.range(2.0, 5.0);
        }
    }

    // -----------------------------------------------------------------------
    // Phase: retail quarter — shopping centre and boutiques (east of business district)
    // -----------------------------------------------------------------------

    fn phase_retail(&mut self) {
        // Modern concrete plaza east of Boundary Street.
        let plaza = rect(192.0, -127.0, 258.0, -60.0);
        self.add_plaza_rect(plaza, PlazaKind::Concrete);

        // The shopping centre itself, facing the embankment street.
        self.add_building(
            BuildingSpec {
                pos: vec2(225.0, -102.0),
                facing: Facing::South,
                width: 56.0,
                depth: 24.0,
                floors: 2,
                style: BuildingStyle::Mall,
                wall: hex(0xd8d4c8),
                roof: hex(0x6a6f74),
                accent: hex(0x2f3a44),
                seed: 301,
            },
            0.5,
        );

        // Boutique row along the southern edge of the plaza.
        const SHOP_WALLS: [u32; 6] = [0xe8e2d4, 0xd9cbb4, 0xc9d4d9, 0xe4d2c2, 0xd4d9c9, 0xe0d8c8];
        let mut x = 196.0;
        let mut i = 0;
        while x < 252.0 {
            let w = self.rng.range(9.0, 13.0).min(254.0 - x);
            if w < 8.0 {
                break;
            }
            // Draw random values before the call: `add_building` borrows self mutably.
            let floors = if self.rng.chance(0.5) { 2 } else { 1 };
            let wall = hex(*self.rng.pick(&SHOP_WALLS));
            let seed = 310 + i;
            self.add_building(
                BuildingSpec {
                    pos: vec2(x + w * 0.5, -68.0),
                    facing: Facing::South,
                    width: w,
                    depth: 10.0,
                    floors,
                    style: BuildingStyle::Mall,
                    wall,
                    roof: hex(0x5c6166),
                    accent: hex(0x2f3a44),
                    seed,
                },
                0.4,
            );
            x += w + 1.5;
            i += 1;
        }

        // Plaza fountain, benches and modern lamps between the mall and the shops.
        self.add_fountain(vec2(225.0, -81.5), 3.4, 2);
        for sx in [-1.0f32, 1.0f32] {
            self.add_bench(vec2(225.0 + sx * 5.4, -81.5), yaw_facing(vec2(-sx, 0.0)));
            self.add_lamp(vec2(225.0 + sx * 16.0, -81.5), LampKind::Business, true);
        }
        for (lx, lz) in [
            (196.0f32, -124.0f32),
            (254.0, -124.0),
            (196.0, -63.0),
            (254.0, -63.0),
        ] {
            self.add_lamp(vec2(lx, lz), LampKind::Business, true);
        }
        // Planters along the mall forecourt.
        for px in [204.0f32, 225.0, 246.0] {
            self.add_planter(vec2(px, -88.5), 1.6, TreeKind::Poplar, 0.95, 5);
        }
    }

    // -----------------------------------------------------------------------
    // Phase: statues in the square, parks and the retail plaza
    // -----------------------------------------------------------------------

    fn phase_statues(&mut self) {
        // Obelisks flanking the central boulevard on the main square.
        self.add_statue(vec2(-10.0, -84.0), 0.0, StatueKind::Obelisk);
        self.add_statue(vec2(10.0, -84.0), 0.0, StatueKind::Obelisk);
        // Figures in the parks, just outside the ring paths.
        self.add_statue(vec2(-99.0, 105.0), 0.8, StatueKind::Figure);
        self.add_statue(vec2(167.75, 103.0), 2.4, StatueKind::Figure);
        // Modern sculpture on the retail plaza.
        self.add_statue(vec2(198.0, -122.0), 1.2, StatueKind::Figure);
    }

    // -----------------------------------------------------------------------
    // Phase: street lamps and tree rows along streets
    // -----------------------------------------------------------------------

    fn phase_street_furniture(&mut self) {
        let roads = self.plan.roads.clone();
        for (idx, road) in roads.iter().enumerate() {
            let horiz = road.horizontal();
            let (min_c, max_c, perp_c) = if horiz {
                (road.a.x.min(road.b.x), road.a.x.max(road.b.x), road.a.y)
            } else {
                (road.a.y.min(road.b.y), road.a.y.max(road.b.y), road.a.x)
            };
            let length = max_c - min_c;
            let (spacing, two_sides, kind, off) = match road.kind {
                RoadKind::Asphalt => (38.0, true, LampKind::Street, road.width * 0.5 + 0.9),
                RoadKind::Cobble => (32.0, false, LampKind::Street, road.width * 0.5 + 0.85),
                RoadKind::Dirt => (44.0, false, LampKind::Suburb, road.width * 0.5 + 0.6),
            };
            if length < 14.0 {
                continue;
            }
            let n = ((length - 8.0) / spacing).round().max(1.0) as i32;
            for k in 0..n {
                let t = if n == 1 {
                    0.5
                } else {
                    k as f32 / (n - 1) as f32
                };
                let along = min_c + 6.0 + t * (length - 12.0);
                for si in 0..if two_sides { 2 } else { 1 } {
                    let s = if two_sides {
                        if si == 0 { 1.0 } else { -1.0 }
                    } else if k % 2 == 0 {
                        1.0
                    } else {
                        -1.0
                    };
                    let p = if horiz {
                        vec2(along, perp_c + s * off)
                    } else {
                        vec2(perp_c + s * off, along)
                    };
                    // Keep lamps out of junctions, bridges and the boulevard crossing.
                    if self.near_other_band(p, idx, 0.9) {
                        continue;
                    }
                    if p.x.abs() < 8.6 && p.y > -60.0 && p.y < -18.0 {
                        continue;
                    }
                    let lit = road.kind != RoadKind::Dirt
                        && p.x.abs() <= 88.0
                        && (-150.0..=140.0).contains(&p.y);
                    self.add_lamp(p, kind, lit);
                }
            }
        }

        // Tree row on the lawn north of Upper Street (west and east of the Manor).
        let mut x: f32 = -150.0;
        while x <= 150.0 {
            if x.abs() >= 30.0 {
                let p = vec2(x, UPPER_Z - 8.0 - 2.7);
                let scale = self.rng.range(0.92, 1.12);
                let variant = self.rng.range_i32(0, 3) as u8;
                self.add_tree_checked(p, TreeKind::Lush, scale, variant, 2.0);
            }
            x += 12.5;
        }

        // Tree row on the south side of South Park Road.
        let mut x: f32 = -150.0;
        while x <= 172.0 {
            let p = vec2(x, SOUTH_PARK_Z + 7.5 + 2.7);
            let kind = if self.rng.chance(0.25) {
                TreeKind::Poplar
            } else {
                TreeKind::Lush
            };
            let scale = self.rng.range(0.95, 1.15);
            let variant = self.rng.range_i32(0, tree_variant_count(kind) as i32 - 1) as u8;
            self.add_tree_checked(p, kind, scale, variant, 2.0);
            x += 12.5;
        }
    }

    // -----------------------------------------------------------------------
    // Phase: corner-lawn reservations that are not part of parks
    // -----------------------------------------------------------------------

    fn phase_lawn_surroundings(&mut self) {
        // Nothing extra yet: formal corner lawns are reserved in `phase_main_square`.
    }

    // -----------------------------------------------------------------------
    // Phase: scattered trees
    // -----------------------------------------------------------------------

    fn scatter_zone(
        &mut self,
        zone: Rect,
        spacing: f32,
        prob: f32,
        kinds: &[TreeKind],
        scale: (f32, f32),
    ) {
        let nx = (zone.width() / spacing).floor().max(1.0) as i32;
        let nz = (zone.height() / spacing).floor().max(1.0) as i32;
        let ox = zone.min.x + (zone.width() - (nx - 1) as f32 * spacing) * 0.5;
        let oz = zone.min.y + (zone.height() - (nz - 1) as f32 * spacing) * 0.5;
        for ix in 0..nx {
            for iz in 0..nz {
                if !self.rng.chance(prob) {
                    continue;
                }
                let pos = vec2(
                    ox + ix as f32 * spacing + self.rng.range(-0.33, 0.33) * spacing,
                    oz + iz as f32 * spacing + self.rng.range(-0.33, 0.33) * spacing,
                );
                if !zone.contains(pos) {
                    continue;
                }
                let kind = *self.rng.pick(kinds);
                let scale = self.rng.range(scale.0, scale.1);
                let variant = self.rng.range_i32(0, tree_variant_count(kind) as i32 - 1) as u8;
                self.add_tree_checked(pos, kind, scale, variant, 2.05);
            }
        }
    }

    fn phase_scatter_trees(&mut self) {
        use TreeKind::*;
        // 1. Sparse base layer over the whole map (fills gaps inside the city and countryside).
        self.scatter_zone(
            rect(-352.0, -312.0, 352.0, 312.0),
            13.0,
            0.28,
            &[Lush, Poplar, Fruit, Lush],
            (0.85, 1.25),
        );

        // 2. Riverside green belt (lawn strips between promenade and embankment streets).
        self.scatter_zone(
            rect(-258.0, -56.0, 258.0, -20.0),
            9.5,
            0.42,
            &[Lush, Lush, Poplar, Fruit],
            (0.85, 1.2),
        );
        self.scatter_zone(
            rect(-258.0, 20.0, 258.0, 56.0),
            9.5,
            0.42,
            &[Lush, Lush, Poplar, Fruit],
            (0.85, 1.2),
        );

        // 3. Historic block courtyards (collect first to avoid borrowing `self.courtyards` inside loop).
        let courtyards = self.courtyards.clone();
        for c in courtyards {
            self.scatter_zone(c, 5.2, 0.62, &[Lush, Fruit, Lush, Poplar], (0.85, 1.12));
        }

        // 4. Parks.
        self.scatter_zone(
            rect(-151.5, 55.5, -72.5, 128.5),
            6.2,
            0.72,
            &[Lush, Lush, Poplar, Fruit],
            (0.9, 1.3),
        );
        self.scatter_zone(
            rect(136.5, 55.5, 177.0, 128.5),
            6.0,
            0.55,
            &[Lush, Poplar, Fruit],
            (0.85, 1.15),
        );

        // 5. Leftover suburban land (between/behind cottage lots, inside the suburbs).
        self.scatter_zone(
            rect(-258.0, -204.0, -170.0, -55.5),
            9.0,
            0.30,
            &[Lush, Poplar, Fruit],
            (0.85, 1.2),
        );
        self.scatter_zone(
            rect(-258.0, 55.5, -170.0, 204.0),
            9.0,
            0.30,
            &[Lush, Poplar, Fruit],
            (0.85, 1.2),
        );

        // 6. Countryside forest belts around the city.
        let forest = &[Lush, Poplar, Lush, Lush];
        self.scatter_zone(
            rect(-354.0, -314.0, -264.0, 314.0),
            10.5,
            0.60,
            forest,
            (0.95, 1.55),
        );
        self.scatter_zone(
            rect(264.0, -314.0, 354.0, 314.0),
            10.5,
            0.60,
            forest,
            (0.95, 1.55),
        );
        self.scatter_zone(
            rect(-264.0, -314.0, 264.0, -208.0),
            10.5,
            0.55,
            forest,
            (0.95, 1.5),
        );
        self.scatter_zone(
            rect(-264.0, 208.0, 264.0, 314.0),
            10.5,
            0.55,
            forest,
            (0.95, 1.5),
        );

        // 7. Outer woodland so the horizon is forest rather than a bare plane.
        self.scatter_zone(
            rect(-690.0, -620.0, -356.0, 620.0),
            16.5,
            0.42,
            forest,
            (1.0, 1.6),
        );
        self.scatter_zone(
            rect(356.0, -620.0, 690.0, 620.0),
            16.5,
            0.42,
            forest,
            (1.0, 1.6),
        );
        self.scatter_zone(
            rect(-356.0, -650.0, 356.0, -316.0),
            16.5,
            0.40,
            forest,
            (1.0, 1.6),
        );
        self.scatter_zone(
            rect(-356.0, 316.0, 356.0, 650.0),
            16.5,
            0.40,
            forest,
            (1.0, 1.6),
        );
    }

    // -----------------------------------------------------------------------
    // Stats
    // -----------------------------------------------------------------------

    fn finalize(&mut self) {
        let p = &self.plan;
        self.plan.stats = PlanStats {
            buildings: p.buildings.len(),
            historic: p
                .buildings
                .iter()
                .filter(|b| b.style == BuildingStyle::Historic)
                .count(),
            towers: p
                .buildings
                .iter()
                .filter(|b| b.style == BuildingStyle::Tower)
                .count(),
            cottages: p
                .buildings
                .iter()
                .filter(|b| b.style == BuildingStyle::Cottage)
                .count(),
            panel_blocks: p
                .buildings
                .iter()
                .filter(|b| b.style == BuildingStyle::PanelBlock)
                .count(),
            malls: p
                .buildings
                .iter()
                .filter(|b| b.style == BuildingStyle::Mall)
                .count(),
            trees: p.trees.len(),
            lamps: p.lamps.len(),
            lit_lamps: p.lamps.iter().filter(|l| l.casts_light).count(),
            benches: p.benches.len(),
            flower_beds: p.flower_beds.len(),
            fountains: p.fountains.len(),
            ponds: p.ponds.len(),
            fences: p.fences.len(),
            roads: p.roads.len(),
            sidewalk_pieces: p.sidewalks.len(),
            statues: p.statues.len(),
            junk: p.junk.len(),
        };
    }
}

// ---------------------------------------------------------------------------
// Sidewalk geometry: strips along each road, trimmed at junctions
// ---------------------------------------------------------------------------

fn build_sidewalks(roads: &[RoadSpec]) -> Vec<Rect> {
    let mut out = Vec::new();
    for (i, r) in roads.iter().enumerate() {
        if r.sidewalk <= 0.0 {
            continue;
        }
        let horiz = r.horizontal();
        let (along_min, along_max, perp_center) = if horiz {
            (r.a.x.min(r.b.x), r.a.x.max(r.b.x), r.a.y)
        } else {
            (r.a.y.min(r.b.y), r.a.y.max(r.b.y), r.a.x)
        };
        for s in [-1.0f32, 1.0f32] {
            let strip_center = perp_center + s * (r.width * 0.5 + r.sidewalk * 0.5);
            let strip_lo = strip_center - r.sidewalk * 0.5;
            let strip_hi = strip_center + r.sidewalk * 0.5;
            let mut cuts: Vec<(f32, f32)> = Vec::new();
            for (j, o) in roads.iter().enumerate() {
                if i == j || o.horizontal() == horiz {
                    continue;
                }
                let (o_center_along, o_half) = if horiz {
                    (o.a.x, o.width * 0.5)
                } else {
                    (o.a.y, o.width * 0.5)
                };
                let (o_min_perp, o_max_perp) = if horiz {
                    (o.a.y.min(o.b.y), o.a.y.max(o.b.y))
                } else {
                    (o.a.x.min(o.b.x), o.a.x.max(o.b.x))
                };
                if o_max_perp > strip_lo + 0.05 && o_min_perp < strip_hi - 0.05 {
                    cuts.push((o_center_along - o_half, o_center_along + o_half));
                }
            }
            cuts.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap_or(std::cmp::Ordering::Equal));
            let mut cursor = along_min;
            let mut pieces: Vec<(f32, f32)> = Vec::new();
            for (c0, c1) in cuts {
                if c1 <= cursor {
                    continue;
                }
                if c0 >= along_max {
                    break;
                }
                if c0 > cursor {
                    pieces.push((cursor, c0.min(along_max)));
                }
                cursor = cursor.max(c1);
            }
            if cursor < along_max {
                pieces.push((cursor, along_max));
            }
            for (p0, p1) in pieces {
                if p1 - p0 < 0.4 {
                    continue;
                }
                let piece = if horiz {
                    rect(
                        p0,
                        strip_center - r.sidewalk * 0.5,
                        p1,
                        strip_center + r.sidewalk * 0.5,
                    )
                } else {
                    rect(
                        strip_center - r.sidewalk * 0.5,
                        p0,
                        strip_center + r.sidewalk * 0.5,
                        p1,
                    )
                };
                out.push(piece);
            }
        }
    }
    out
}

// ---------------------------------------------------------------------------
// Tests: the plan must be deterministic and contain all city zones
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    /// Key architecture invariant: one seed => byte-identical city plan.
    /// Without this test, regressions in the generator go unnoticed.
    #[test]
    fn plan_is_deterministic_for_same_seed() {
        let a = build_city_plan();
        let b = build_city_plan();
        assert_eq!(a, b, "CityPlan must be identical for the same DEFAULT_SEED");
    }

    /// Perf regression guard: plan generation runs once at startup and must
    /// stay far below a second even on slow machines. A 10x slowdown means
    /// a pathological regression in the generator.
    #[test]
    fn plan_generation_stays_within_time_budget() {
        let start = std::time::Instant::now();
        let _ = build_city_plan();
        let elapsed = start.elapsed().as_secs_f64();
        assert!(
            elapsed < 1.0,
            "plan generation took {elapsed:.2}s — investigate a performance regression"
        );
    }

    /// The plan must contain all three city zones and their key objects.
    #[test]
    fn plan_contains_all_zones() {
        let plan = build_city_plan();
        assert!(!plan.roads.is_empty(), "road network missing");
        assert!(!plan.buildings.is_empty(), "buildings missing");

        let has = |style: BuildingStyle| plan.buildings.iter().any(|b| b.style == style);
        // Rich center.
        assert!(has(BuildingStyle::Manor), "mayor's manor missing");
        assert!(has(BuildingStyle::Tower), "business towers missing");
        assert!(has(BuildingStyle::Mall), "shopping centre missing");
        assert!(!plan.fountains.is_empty(), "fountains missing");
        assert!(!plan.statues.is_empty(), "statues missing");
        // Industrial outskirts live in island/industry.rs (world space),
        // not in the plan; the plan only covers the city plateau.
        // Slum district.
        assert!(has(BuildingStyle::PanelBlock), "panel blocks missing");
        assert!(!plan.junk.is_empty(), "slum junk missing");
        assert!(
            plan.roads.iter().any(|r| r.kind == RoadKind::Dirt),
            "slum dirt lanes missing"
        );
    }
}
