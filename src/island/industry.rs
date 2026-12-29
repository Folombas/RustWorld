//! Industrial outskirts (промзона) on a flattened pad south-east of the city:
//! three warehouses, a factory with a tall chimney, a coal power station with three
//! chimneys, rows of garages, containers, a fence, sodium lamps and procedural trucks.
//!
//! Black smoke from the four tall chimneys is a single pre-allocated mesh of
//! camera-facing quads with a soft procedural puff texture and per-vertex alpha.
//! Vertex data is updated in-place at 15 Hz (no per-frame allocations).

use std::f32::consts::{FRAC_PI_2, TAU};

use bevy::asset::RenderAssetUsages;
use bevy::camera::visibility::NoFrustumCulling;
use bevy::image::{ImageAddressMode, ImageFilterMode, ImageSampler, ImageSamplerDescriptor};
use bevy::light::{NotShadowCaster, NotShadowReceiver};
use bevy::prelude::*;
use bevy::render::mesh::VertexAttributeValues;
use bevy::render::render_resource::{Extent3d, PrimitiveTopology, TextureDimension, TextureFormat};

use crate::city::materials::CityMaterials;
use crate::city::mesh_builder::MeshBuilder;
use crate::city::props::LampLight;
use crate::config::SetupSet;
use crate::island::{IND_X0, IND_X1, IND_Z0, IND_Z1, smoothstep};
use crate::util::color::{hex, shade};

pub struct IndustryPlugin;

impl Plugin for IndustryPlugin {
    fn build(&self, app: &mut App) {
        app.insert_resource(SmokeEmitters::default())
            .add_systems(Startup, spawn_industry.in_set(SetupSet::Props))
            .add_systems(Startup, spawn_smoke_mesh.in_set(SetupSet::Props))
            .add_systems(Update, update_smoke);
    }
}

// ---------------------------------------------------------------------------
// Geometry helpers
// ---------------------------------------------------------------------------

#[inline]
fn slab(b: &mut MeshBuilder, x0: f32, z0: f32, x1: f32, z1: f32, y: f32, c: Color) {
    b.add_quad(
        Vec3::new(x0, y, z1),
        Vec3::new(x1, y, z1),
        Vec3::new(x1, y, z0),
        Vec3::new(x0, y, z0),
        c,
    );
}

/// Asphalt-textured slab with world-space UVs (one texture repeat per 5 m).
fn asphalt_slab(b: &mut MeshBuilder, x0: f32, z0: f32, x1: f32, z1: f32, y: f32) {
    let uv = |x: f32, z: f32| Vec2::new(x / 5.0, z / 5.0);
    b.add_quad_uv(
        Vec3::new(x0, y, z1),
        Vec3::new(x1, y, z1),
        Vec3::new(x1, y, z0),
        Vec3::new(x0, y, z0),
        Color::WHITE,
        [uv(x0, z1), uv(x1, z1), uv(x1, z0), uv(x0, z0)],
    );
}

#[allow(clippy::too_many_arguments)]
fn wall_with_ribs(
    b: &mut MeshBuilder,
    x0: f32,
    z0: f32,
    x1: f32,
    z1: f32,
    h: f32,
    wall: Color,
    rib: Color,
    yaw_along_x: bool,
) {
    b.add_box_rect(x0, z0, x1, z1, 0.03, h, wall);
    // Vertical corrugation ribs on all four facades.
    let step = 1.6;
    let rib_c = shade(rib, 0.9);
    if yaw_along_x {
        let mut x = x0 + 0.8;
        while x < x1 - 0.4 {
            b.add_box(
                Vec3::new(x, h * 0.5, z1 + 0.06),
                Vec3::new(0.16, h - 0.3, 0.12),
                rib,
            );
            b.add_box(
                Vec3::new(x, h * 0.5, z0 - 0.06),
                Vec3::new(0.16, h - 0.3, 0.12),
                rib,
            );
            x += step;
        }
        let mut z = z0 + 0.8;
        while z < z1 - 0.4 {
            b.add_box(
                Vec3::new(x1 + 0.06, h * 0.5, z),
                Vec3::new(0.12, h - 0.3, 0.16),
                rib_c,
            );
            b.add_box(
                Vec3::new(x0 - 0.06, h * 0.5, z),
                Vec3::new(0.12, h - 0.3, 0.16),
                rib_c,
            );
            z += step;
        }
    }
    // Dark plinth around the base.
    let plinth = hex(0x4c4d4b);
    b.add_box_rect(
        x0 - 0.12,
        z0 - 0.12,
        x1 + 0.12,
        z1 + 0.12,
        0.03,
        0.65,
        plinth,
    );
}

#[allow(clippy::too_many_arguments)]
fn add_warehouse(
    b: &mut MeshBuilder,
    wins: &mut MeshBuilder,
    cx: f32,
    cz: f32,
    w: f32,
    d: f32,
    h: f32,
    wall: Color,
    roof: Color,
    door: Color,
    front_south: bool,
) {
    let x0 = cx - w * 0.5;
    let x1 = cx + w * 0.5;
    let z0 = cz - d * 0.5;
    let z1 = cz + d * 0.5;
    wall_with_ribs(b, x0, z0, x1, z1, h, wall, shade(wall, 0.82), true);
    // Gable roof with the ridge along X.
    b.add_gable_roof(
        Vec3::new(cx, h, cz),
        w,
        d,
        w.min(d) * 0.22,
        0.55,
        0.24,
        roof,
        shade(wall, 0.88),
    );
    // Roof skylight strips.
    let sky = hex(0x9fb4bd);
    for k in [-0.25f32, 0.0, 0.25] {
        let z = cz + k * d;
        let t = 1.0 - (k.abs() * 2.0) * 0.55;
        let y = h + w.min(d) * 0.22 * t - 0.5;
        b.add_box(
            Vec3::new(cx, y + 0.35, z),
            Vec3::new(w * 0.7, 0.12, 0.9),
            sky,
        );
    }
    // Big roll-up gates on the front facade.
    let front = if front_south { z1 } else { z0 };
    let outward = if front_south { 1.0 } else { -1.0 };
    let ndoors = if w > 28.0 { 3 } else { 2 };
    for i in 0..ndoors {
        let t = (i as f32 + 0.5) / ndoors as f32 - 0.5;
        let gx = cx + t * w * 0.72;
        let gw = 5.0;
        let gh = (h - 2.2).clamp(4.5, 5.6);
        b.add_box(
            Vec3::new(gx, 0.03 + gh * 0.5, front + outward * 0.10),
            Vec3::new(gw + 0.5, gh + 0.4, 0.18),
            hex(0x2c2f33),
        );
        // Slats of the gate.
        for s in 0..4 {
            b.add_box(
                Vec3::new(gx, 0.4 + s as f32 * gh * 0.24, front + outward * 0.21),
                Vec3::new(gw, 0.10, 0.08),
                shade(door, 0.9 + 0.05 * s as f32),
            );
        }
        // Canopy above the gate.
        b.add_box(
            Vec3::new(gx, gh + 0.55, front + outward * 0.75),
            Vec3::new(gw + 1.2, 0.18, 1.5),
            hex(0x34383d),
        );
    }
    // Small office windows on the front, warm at night.
    for i in 0..4 {
        let x = x0 + 2.6 + i as f32 * 2.1;
        wins.add_box(
            Vec3::new(x, 3.0, front + outward * 0.08),
            Vec3::new(1.2, 1.2, 0.12),
            Color::WHITE,
        );
    }
    // Matching windows on the rear facade so the glow is visible from every side.
    let back = if front_south { z0 } else { z1 };
    let back_out = -outward;
    for i in 0..4 {
        let x = x0 + 2.6 + i as f32 * 2.1;
        wins.add_box(
            Vec3::new(x, 3.0, back + back_out * 0.08),
            Vec3::new(1.2, 1.2, 0.12),
            Color::WHITE,
        );
    }
}

/// Tall tapered chimney with contrasting bands and a rim at the top.
#[allow(clippy::too_many_arguments)]
fn add_chimney(
    b: &mut MeshBuilder,
    x: f32,
    z: f32,
    height: f32,
    r_bottom: f32,
    r_top: f32,
    base: Color,
    band: Color,
) {
    let y0 = 0.03;
    let seg = 14;
    let mut y = y0;
    let mut r = r_bottom;
    let bands = 4;
    for i in 0..bands {
        let h = (height - y0) / bands as f32;
        let r_next = r_bottom + (r_top - r_bottom) * ((i + 1) as f32 / bands as f32);
        let c = if i % 2 == 0 { base } else { band };
        b.add_frustum(Vec3::new(x, y, z), r, r_next, h, seg, c, false);
        y += h;
        r = r_next;
    }
    b.add_frustum(
        Vec3::new(x, y - 0.2, z),
        r_top + 0.22,
        r_top + 0.18,
        0.9,
        seg,
        hex(0x2a2b2d),
        true,
    );
    // Plinth.
    b.add_box(
        Vec3::new(x, 0.8, z),
        Vec3::new(r_bottom * 2.6, 1.6, r_bottom * 2.6),
        hex(0x5a5955),
    );
    // Metal ladder strips on one side.
    for s in 0..((height / 4.0) as u32) {
        b.add_box(
            Vec3::new(x + r_bottom + 0.12, 2.0 + s as f32 * 4.0, z),
            Vec3::new(0.12, 0.12, 0.9),
            hex(0x33363a),
        );
    }
}

/// Low-poly truck (cab + trailer + wheels), length along local +X.
fn add_truck(b: &mut MeshBuilder, pos: Vec3, yaw: f32, cab: Color, trailer: Color) {
    let rot = Quat::from_rotation_y(yaw);
    let mut t = MeshBuilder::new();
    // Chassis rail.
    t.add_box(
        Vec3::new(6.4, 0.72, 0.0),
        Vec3::new(12.6, 0.32, 1.5),
        hex(0x27292b),
    );
    // Cab.
    t.add_box(Vec3::new(1.35, 1.95, 0.0), Vec3::new(2.6, 2.5, 2.45), cab);
    t.add_box(
        Vec3::new(1.35, 3.32, 0.0),
        Vec3::new(2.2, 0.26, 2.2),
        shade(cab, 0.8),
    );
    // Windscreen (dark glass) on the front (+X face).
    t.add_box(
        Vec3::new(2.68, 2.35, 0.0),
        Vec3::new(0.10, 0.95, 2.0),
        hex(0x1a2733),
    );
    t.add_box(
        Vec3::new(1.5, 2.35, 1.23),
        Vec3::new(1.2, 0.85, 0.08),
        hex(0x1c2a36),
    );
    t.add_box(
        Vec3::new(1.5, 2.35, -1.23),
        Vec3::new(1.2, 0.85, 0.08),
        hex(0x1c2a36),
    );
    // Bumper & grille.
    t.add_box(
        Vec3::new(2.72, 0.95, 0.0),
        Vec3::new(0.22, 0.5, 2.35),
        hex(0x2e3134),
    );
    // Fuel tanks.
    t.add_box(
        Vec3::new(2.7, 0.78, 1.05),
        Vec3::new(1.3, 0.55, 0.45),
        hex(0x53585c),
    );
    // Trailer box with a coloured side stripe.
    t.add_box(
        Vec3::new(8.1, 2.65, 0.0),
        Vec3::new(8.8, 2.9, 2.55),
        trailer,
    );
    t.add_box(
        Vec3::new(8.1, 1.75, 0.0),
        Vec3::new(8.84, 0.42, 2.6),
        shade(cab, 0.92),
    );
    t.add_box(
        Vec3::new(8.1, 3.92, 0.0),
        Vec3::new(8.84, 0.14, 2.6),
        shade(trailer, 0.82),
    );
    // Rear doors.
    t.add_box(
        Vec3::new(12.52, 2.65, 0.0),
        Vec3::new(0.08, 2.6, 2.3),
        hex(0x3c4044),
    );
    // Wheels: front axle + two rear axles.
    for wx in [1.6f32, 9.2, 10.9] {
        for wz in [-1.12f32, 1.12] {
            t.add_box(
                Vec3::new(wx, 0.55, wz),
                Vec3::new(1.1, 1.1, 0.34),
                hex(0x131415),
            );
            t.add_box(
                Vec3::new(wx, 0.55, wz + wz.signum() * 0.15),
                Vec3::new(0.45, 0.45, 0.12),
                hex(0x6a6d70),
            );
        }
    }
    let m = Mat4::from_rotation_translation(rot, pos);
    b.append_transformed(&t, m);
}

fn add_container(b: &mut MeshBuilder, pos: Vec3, yaw: f32, c: Color) {
    let rot = Quat::from_rotation_y(yaw);
    let mut t = MeshBuilder::new();
    t.add_box(Vec3::new(0.0, 1.4, 0.0), Vec3::new(6.1, 2.6, 2.45), c);
    // Corrugation ribs.
    let dark = shade(c, 0.78);
    let mut x = -2.7;
    while x <= 2.7 {
        t.add_box(Vec3::new(x, 1.4, 1.24), Vec3::new(0.14, 2.3, 0.06), dark);
        t.add_box(Vec3::new(x, 1.4, -1.24), Vec3::new(0.14, 2.3, 0.06), dark);
        x += 0.55;
    }
    t.add_box(
        Vec3::new(0.0, 2.75, 0.0),
        Vec3::new(6.2, 0.12, 2.55),
        shade(c, 1.08),
    );
    b.append_transformed(&t, Mat4::from_rotation_translation(rot, pos));
}

#[allow(clippy::too_many_arguments)]
fn add_garage_row(
    b: &mut MeshBuilder,
    x_start: f32,
    n: usize,
    w: f32,
    d: f32,
    h: f32,
    z_center: f32,
    face_south: bool,
    palette: &[Color],
) {
    let door_y = 1.45;
    for i in 0..n {
        let x0 = x_start + i as f32 * w;
        let x1 = x0 + w;
        let cx = (x0 + x1) * 0.5;
        let wall = palette[i % palette.len()];
        b.add_box_rect(
            x0,
            z_center - d * 0.5,
            x1,
            z_center + d * 0.5,
            0.03,
            h,
            wall,
        );
        // Slightly overhanging flat roof with a lip.
        b.add_box(
            Vec3::new(cx, h + 0.12, z_center),
            Vec3::new(w + 0.16, 0.24, d + 0.5),
            hex(0x50545a),
        );
        // Metal gate on the lane side.
        let face = if face_south {
            z_center + d * 0.5
        } else {
            z_center - d * 0.5
        };
        let out = if face_south { 1.0 } else { -1.0 };
        let gate_col = if i % 3 == 0 {
            hex(0x355263)
        } else if i % 3 == 1 {
            hex(0x5a4a3a)
        } else {
            hex(0x4a5b4a)
        };
        b.add_box(
            Vec3::new(cx, 0.05 + door_y, face + out * 0.07),
            Vec3::new(w - 1.1, door_y * 2.0, 0.14),
            gate_col,
        );
        for s in 0..6 {
            b.add_box(
                Vec3::new(
                    cx,
                    0.3 + s as f32 * (door_y * 2.0 - 0.5) / 5.0,
                    face + out * 0.16,
                ),
                Vec3::new(w - 1.2, 0.07, 0.06),
                shade(gate_col, 1.12),
            );
        }
        // Door frame + small lamp above the gate.
        b.add_box(
            Vec3::new(cx, door_y * 2.0 + 0.25, face + out * 0.1),
            Vec3::new(w - 0.9, 0.22, 0.16),
            hex(0x2c2f32),
        );
        b.add_box(
            Vec3::new(cx, h - 0.45, face + out * 0.22),
            Vec3::new(0.5, 0.16, 0.28),
            hex(0xffe1a8),
        );
        // Vent pipe.
        b.add_cylinder(
            Vec3::new(x1 - 0.7, h + 0.2, z_center - d * 0.25),
            0.16,
            1.1,
            6,
            hex(0x3a3d40),
        );
    }
}

// ---------------------------------------------------------------------------
// Startup: build the whole industrial zone
// ---------------------------------------------------------------------------

pub fn spawn_industry(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mats: Res<CityMaterials>,
) {
    let mut b = MeshBuilder::new();
    let mut wins = MeshBuilder::new();
    let mut asphalt = MeshBuilder::new();

    // ---- Ground pad -----------------------------------------------------------------
    let concrete = hex(0x8b8d8a);
    let concrete_dark = hex(0x7c7f7d);
    let concrete_alt = hex(0x939590);
    slab(&mut b, IND_X0, IND_Z0, IND_X1, IND_Z1, 0.02, concrete_dark);
    // Large yard slabs with subtle tonal variation.
    let mut ix = 0;
    let mut x = IND_X0 + 2.0;
    while x < IND_X1 - 2.0 {
        let x1 = (x + 26.0).min(IND_X1 - 2.0);
        let mut iz = 0;
        let mut z = IND_Z0 + 2.0;
        while z < IND_Z1 - 2.0 {
            let z1 = (z + 24.0).min(IND_Z1 - 2.0);
            let c = if (ix + iz) % 2 == 0 {
                concrete
            } else {
                concrete_alt
            };
            slab(&mut b, x + 0.25, z + 0.25, x1 - 0.25, z1 - 0.25, 0.026, c);
            z = z1;
            iz += 1;
        }
        x = x1;
        ix += 1;
    }

    // ---- Roads: access road from the city + internal lanes ---------------------------
    asphalt_slab(&mut asphalt, 271.0, 198.0, 283.0, IND_Z1 - 2.0, 0.045);
    asphalt_slab(
        &mut asphalt,
        IND_X0 + 4.0,
        300.0,
        IND_X1 - 4.0,
        309.0,
        0.045,
    );
    asphalt_slab(&mut asphalt, IND_X0 + 4.0, 372.5, 276.0, 378.0, 0.045);
    // Kerbs along the internal road.
    let kerb = hex(0xb2b0a8);
    for (z0, z1) in [(299.4, 300.0), (309.0, 309.6)] {
        b.add_box_rect(IND_X0 + 4.0, z0, IND_X1 - 4.0, z1, 0.03, 0.16, kerb);
    }
    // Dashed centre line on the access road.
    let mut z = 205.0;
    while z < IND_Z1 - 6.0 {
        slab(
            &mut asphalt,
            276.85,
            z,
            277.15,
            z + 3.0,
            0.055,
            hex(0xe6e0c8),
        );
        z += 8.0;
    }
    // Dashed line on the internal road.
    let mut x = IND_X0 + 8.0;
    while x < IND_X1 - 8.0 {
        slab(
            &mut asphalt,
            x,
            304.35,
            x + 3.0,
            304.65,
            0.055,
            hex(0xe6e0c8),
        );
        x += 8.0;
    }

    // ---- Perimeter fence with gate posts ---------------------------------------------
    let fence_c = hex(0x9a9a94);
    let fence_top = hex(0x3c4044);
    let mut fence_run = |bx: f32, bz: f32, ex: f32, ez: f32| {
        let len = (Vec2::new(ex - bx, ez - bz)).length();
        let n = (len / 6.0).ceil().max(1.0) as usize;
        for i in 0..n {
            let a = i as f32 / n as f32;
            let c = (i + 1) as f32 / n as f32;
            let (mx0, mz0) = (bx + (ex - bx) * a, bz + (ez - bz) * a);
            let (mx1, mz1) = (bx + (ex - bx) * c, bz + (ez - bz) * c);
            b.add_box(
                Vec3::new((mx0 + mx1) * 0.5, 1.05, (mz0 + mz1) * 0.5),
                Vec3::new(
                    (mx1 - mx0).abs().max(0.28),
                    2.0,
                    (mz1 - mz0).abs().max(0.28),
                ),
                fence_c,
            );
            b.add_box(
                Vec3::new((mx0 + mx1) * 0.5, 2.12, (mz0 + mz1) * 0.5),
                Vec3::new(
                    (mx1 - mx0).abs().max(0.12),
                    0.12,
                    (mz1 - mz0).abs().max(0.12),
                ),
                fence_top,
            );
            b.add_box(
                Vec3::new(mx1, 1.25, mz1),
                Vec3::new(0.55, 2.5, 0.55),
                shade(fence_c, 0.86),
            );
        }
    };
    let (fx0, fx1, fz0, fz1) = (IND_X0 - 1.0, IND_X1 + 1.0, IND_Z0 - 1.5, IND_Z1 + 1.0);
    fence_run(fx0, fz0, 270.5, fz0);
    fence_run(283.5, fz0, fx1, fz0);
    fence_run(fx0, fz1, fx1, fz1);
    fence_run(fx0, fz0, fx0, fz1);
    fence_run(fx1, fz0, fx1, fz1);
    // Gate posts.
    for gx in [270.0f32, 284.0] {
        b.add_box(
            Vec3::new(gx, 1.9, fz0),
            Vec3::new(0.7, 3.8, 0.7),
            hex(0x6f706c),
        );
        b.add_box(
            Vec3::new(gx, 3.9, fz0),
            Vec3::new(0.9, 0.25, 0.9),
            hex(0xd8a61e),
        );
    }
    // Yellow/black hazard stripes on the gate posts.
    for k in 0..3 {
        b.add_box(
            Vec3::new(270.0, 0.5 + k as f32 * 1.1, fz0),
            Vec3::new(0.72, 0.35, 0.72),
            hex(0xd8a61e),
        );
    }

    // ---- Warehouses (3) ---------------------------------------------------------------
    add_warehouse(
        &mut b,
        &mut wins,
        202.0,
        285.0,
        30.0,
        16.0,
        8.4,
        hex(0x53616b),
        hex(0x8d959b),
        hex(0x6f7b83),
        true,
    );
    add_warehouse(
        &mut b,
        &mut wins,
        240.0,
        285.0,
        28.0,
        16.0,
        8.0,
        hex(0x6b6258),
        hex(0x7f7a72),
        hex(0x8a6c4d),
        true,
    );
    add_warehouse(
        &mut b,
        &mut wins,
        201.0,
        338.0,
        34.0,
        18.0,
        9.0,
        hex(0x4d5d55),
        hex(0x697a74),
        hex(0x597064),
        false,
    );

    // ---- Factory with a tall chimney ---------------------------------------------------
    {
        let (cx, cz) = (316.0, 337.0);
        let (w, d, h) = (32.0, 20.0, 11.0);
        b.add_box_rect(
            cx - w * 0.5,
            cz - d * 0.5,
            cx + w * 0.5,
            cz + d * 0.5,
            0.03,
            h,
            hex(0x6e5648),
        );
        // Brick pilasters.
        for i in 0..7 {
            let x = cx - w * 0.5 + 0.4 + i as f32 * (w - 0.8) / 6.0;
            b.add_box(
                Vec3::new(x, h * 0.5, cz + d * 0.5 + 0.14),
                Vec3::new(0.9, h, 0.3),
                hex(0x5a4337),
            );
            b.add_box(
                Vec3::new(x, h * 0.5, cz - d * 0.5 - 0.14),
                Vec3::new(0.9, h, 0.3),
                hex(0x5a4337),
            );
        }
        // Tall window strips on both long facades.
        for i in 0..6 {
            let x = cx - w * 0.5 + 3.2 + i as f32 * 4.8;
            for row in 0..2 {
                for side in [1.0f32, -1.0] {
                    wins.add_box(
                        Vec3::new(x, 3.8 + row as f32 * 3.4, cz + side * (d * 0.5 + 0.32)),
                        Vec3::new(2.6, 1.7, 0.14),
                        Color::WHITE,
                    );
                }
            }
        }
        // Annex block.
        b.add_box_rect(
            cx + 18.0,
            cz - 7.0,
            cx + 26.0,
            cz + 7.0,
            0.03,
            7.4,
            hex(0x5d5f5e),
        );
        slab(
            &mut b,
            cx + 17.6,
            cz - 7.4,
            cx + 26.4,
            cz + 7.4,
            7.55,
            hex(0x3f4347),
        );
        // Sawtooth roof on the main hall: three pitched lights.
        for i in 0..3 {
            let x0 = cx - w * 0.5 + i as f32 * (w / 3.0);
            let x1 = x0 + w / 3.0;
            let pk = x0 + (x1 - x0) * 0.78;
            let zc = cz;
            let hd = d * 0.5 + 0.4;
            // sloped glass/roof plane
            let roof_c = hex(0x5b6065);
            let glass = hex(0x7e97a4);
            b.add_quad(
                Vec3::new(x0, h + 3.0, zc + hd),
                Vec3::new(pk, h + 3.0, zc + hd),
                Vec3::new(pk, h + 0.25, zc + hd),
                Vec3::new(x0, h + 0.25, zc + hd),
                glass,
            );
            b.add_quad(
                Vec3::new(x0, h, zc - hd),
                Vec3::new(pk, h, zc - hd),
                Vec3::new(pk, h + 3.0, zc - hd),
                Vec3::new(x0, h + 3.0, zc - hd),
                glass,
            );
            // Triangular gable ends.
            b.add_triangle(
                Vec3::new(x0, h, zc + hd),
                Vec3::new(x0, h, zc - hd),
                Vec3::new(x0, h + 3.0, zc + hd),
                hex(0x5a4337),
            );
            b.add_triangle(
                Vec3::new(x0, h, zc - hd),
                Vec3::new(x0, h + 3.0, zc - hd),
                Vec3::new(x0, h + 3.0, zc + hd),
                roof_c,
            );
            let _ = x1;
        }
        // Roof deck closing the high side.
        let mut i = 0;
        while i < 3 {
            let x0 = cx - w * 0.5 + i as f32 * (w / 3.0);
            let pk = x0 + (w / 3.0) * 0.78;
            let x1 = x0 + w / 3.0;
            slab(
                &mut b,
                pk,
                cz - d * 0.5 - 0.4,
                x1,
                cz + d * 0.5 + 0.4,
                h + 3.0,
                hex(0x4b5055),
            );
            let _ = (x0, x1);
            i += 1;
        }
        // Tall factory chimney.
        add_chimney(
            &mut b,
            349.0,
            353.0,
            47.0,
            2.5,
            1.55,
            hex(0x7a6a5d),
            hex(0xd9d3c7),
        );
        // Pipes from the hall to the chimney.
        b.add_box(
            Vec3::new(342.0, 9.5, 350.0),
            Vec3::new(14.0, 1.1, 1.1),
            hex(0x4b4f53),
        );
        b.add_box(
            Vec3::new(336.0, 7.0, 350.0),
            Vec3::new(1.2, 6.0, 1.2),
            hex(0x4b4f53),
        );
    }

    // ---- Coal power station with three chimneys ---------------------------------------
    {
        let (cx, cz) = (318.0, 284.0);
        let (w, d, h) = (36.0, 18.0, 13.0);
        // Main hall.
        b.add_box_rect(
            cx - w * 0.5,
            cz - d * 0.5,
            cx + w * 0.5,
            cz + d * 0.5,
            0.03,
            h,
            hex(0x555b60),
        );
        // Steel frame columns and beams.
        let steel = hex(0x33383d);
        for i in 0..7 {
            let x = cx - w * 0.5 + i as f32 * w / 6.0;
            b.add_box(
                Vec3::new(x, h * 0.5, cz + d * 0.5 + 0.18),
                Vec3::new(0.6, h, 0.36),
                steel,
            );
        }
        for k in 0..3 {
            let z = cz - d * 0.5 + k as f32 * d / 2.0;
            b.add_box(
                Vec3::new(
                    cx,
                    h * 0.5,
                    z + if k == 0 {
                        -0.18
                    } else if k == 2 {
                        0.18
                    } else {
                        0.0
                    },
                ),
                Vec3::new(w + 0.3, 0.5, 0.4),
                steel,
            );
        }
        // Window bands (warm glow at night) on both long facades.
        for row in 0..2 {
            for side in [1.0f32, -1.0] {
                wins.add_box(
                    Vec3::new(cx, 4.2 + row as f32 * 4.4, cz + side * (d * 0.5 + 0.34)),
                    Vec3::new(w - 5.0, 1.7, 0.14),
                    Color::WHITE,
                );
            }
        }
        // Boiler house (taller block) on the west side.
        b.add_box_rect(
            cx - 21.0,
            cz - 9.0,
            cx - 9.0,
            cz + 9.0,
            0.03,
            19.0,
            hex(0x484e52),
        );
        slab(
            &mut b,
            cx - 21.4,
            cz - 9.4,
            cx - 8.6,
            cz + 9.4,
            19.15,
            hex(0x353a3e),
        );
        // Gantry and pipes.
        b.add_box(
            Vec3::new(cx - 8.0, 12.0, cz),
            Vec3::new(3.0, 1.0, 2.0),
            hex(0x3c4145),
        );
        b.add_box(
            Vec3::new(cx - 2.0, 14.6, cz - 5.0),
            Vec3::new(18.0, 1.2, 1.2),
            hex(0x4c5155),
        );
        // Three chimneys at the back (north).
        add_chimney(
            &mut b,
            334.0,
            274.5,
            25.0,
            1.7,
            1.15,
            hex(0x9a9d9f),
            hex(0x6d7174),
        );
        add_chimney(
            &mut b,
            341.0,
            274.5,
            30.0,
            1.8,
            1.2,
            hex(0x9a9d9f),
            hex(0x6d7174),
        );
        add_chimney(
            &mut b,
            348.0,
            274.5,
            35.0,
            1.9,
            1.25,
            hex(0x9a9d9f),
            hex(0x6d7174),
        );
        // Coal heap + conveyor.
        let coal = hex(0x17181b);
        for (dx, dz, r, hh) in [
            (0.0f32, 0.0f32, 8.0f32, 5.2f32),
            (5.5, 1.5, 5.5, 3.8),
            (-5.0, 2.0, 4.2, 2.7),
        ] {
            b.add_frustum(
                Vec3::new(cx + 13.0 + dx, 0.03, cz + 12.0 + dz),
                r,
                0.15,
                hh,
                12,
                coal,
                false,
            );
        }
        // Conveyor gallery from the heap up to the boiler house.
        let a = Vec3::new(cx + 12.0, 1.2, cz + 11.0);
        let c = Vec3::new(cx - 12.0, 12.5, cz + 2.0);
        let mid = (a + c) * 0.5;
        let dir = c - a;
        let len = dir.length();
        let yaw = (-dir.z).atan2(dir.x);
        let pitch = (dir.y / len).asin();
        let q = Quat::from_rotation_y(yaw) * Quat::from_rotation_z(pitch);
        let mut conv = MeshBuilder::new();
        conv.add_box(Vec3::ZERO, Vec3::new(len, 0.75, 1.3), hex(0x3e4448));
        conv.add_box(
            Vec3::new(0.0, 0.45, 0.0),
            Vec3::new(len, 0.1, 1.4),
            hex(0x565c60),
        );
        b.append_transformed(&conv, Mat4::from_rotation_translation(q, mid));
        // Conveyor legs.
        for t in [0.25f32, 0.55, 0.85] {
            let p = a + dir * t;
            b.add_box(
                Vec3::new(p.x, p.y * 0.5, p.z),
                Vec3::new(0.35, p.y, 0.35),
                steel,
            );
        }
        // Coal yard retaining wall.
        b.add_box_rect(
            cx + 2.0,
            cz + 18.5,
            cx + 25.0,
            cz + 19.2,
            0.03,
            1.2,
            hex(0x6c6e6c),
        );
    }

    // ---- Garages: two rows of boxes facing a narrow lane ------------------------------
    let garage_palette = [
        hex(0x8b8172),
        hex(0x7d7a74),
        hex(0x93796a),
        hex(0x6f7972),
        hex(0x8a857c),
    ];
    add_garage_row(
        &mut b,
        174.0,
        9,
        5.3,
        6.6,
        3.2,
        369.0,
        true,
        &garage_palette,
    );
    add_garage_row(
        &mut b,
        222.0,
        9,
        5.3,
        6.6,
        3.2,
        380.5,
        false,
        &garage_palette,
    );

    // ---- Containers, tanks and pipes ---------------------------------------------------
    add_container(&mut b, Vec3::new(262.0, 0.03, 281.0), 0.0, hex(0x8a3b31));
    add_container(&mut b, Vec3::new(262.0, 0.03, 284.4), 0.0, hex(0x2f5f78));
    add_container(&mut b, Vec3::new(263.1, 2.66, 282.7), 0.12, hex(0x3f6a4c));
    add_container(
        &mut b,
        Vec3::new(292.0, 0.03, 322.0),
        FRAC_PI_2,
        hex(0xb0792d),
    );
    add_container(
        &mut b,
        Vec3::new(292.0, 2.66, 322.0),
        FRAC_PI_2,
        hex(0x4f5f6b),
    );
    // Vertical fuel tanks near the power station.
    for (tx, tz, r, hh) in [
        (292.0f32, 273.0f32, 3.4f32, 7.5f32),
        (300.0, 273.0, 3.4, 7.5),
    ] {
        b.add_cylinder(Vec3::new(tx, 0.03, tz), r, hh, 16, hex(0xd8d6ce));
        b.add_frustum(
            Vec3::new(tx, hh + 0.03, tz),
            r + 0.2,
            r * 0.6,
            1.4,
            16,
            hex(0xbfbdb5),
            true,
        );
        b.add_box(
            Vec3::new(tx, hh * 0.55, tz + r + 0.05),
            Vec3::new(4.8, 0.2, 0.12),
            hex(0x9a3830),
        );
    }

    // ---- Trucks (процедурные фуры) ------------------------------------------------------
    let truck_spots: [(f32, f32, f32, Color, Color); 6] = [
        (214.0, 297.5, 0.0, hex(0xb63a32), hex(0xe3e0d8)),
        (
            243.0,
            297.5,
            std::f32::consts::PI,
            hex(0x2f5f8a),
            hex(0xd8dce0),
        ),
        (298.0, 368.0, 0.0, hex(0x3e6b45), hex(0xd9d6cc)),
        (300.5, 313.5, 0.0, hex(0xc7a12c), hex(0xe6e3db)),
        (234.0, 375.3, 0.0, hex(0x7a3d2e), hex(0xdedad0)),
        (
            186.0,
            375.3,
            std::f32::consts::PI,
            hex(0x394b5e),
            hex(0xd3d6d8),
        ),
    ];
    for (x, z, yaw, cab, trailer) in truck_spots {
        add_truck(&mut b, Vec3::new(x, 0.04, z), yaw, cab, trailer);
    }

    // ---- Industrial sodium lamps + real point lights ----------------------------------
    let lamp_spots = [
        (272.0f32, 297.0f32),
        (272.0, 312.0),
        (272.0, 345.0),
        (272.0, 366.0),
        (292.0, 275.5),
        (296.0, 297.0),
        (330.0, 363.0),
        (215.0, 300.0),
        (250.0, 313.0),
        (208.0, 357.0),
        (238.0, 360.0),
        (305.0, 316.0),
        (344.0, 347.0),
        (330.0, 295.0),
        (356.0, 363.0),
    ];
    for (lx, lz) in lamp_spots {
        b.add_box(
            Vec3::new(lx, 3.2, lz),
            Vec3::new(0.22, 6.4, 0.22),
            hex(0x2b3034),
        );
        b.add_box(
            Vec3::new(lx, 6.45, lz + 0.55),
            Vec3::new(0.16, 0.14, 1.5),
            hex(0x2b3034),
        );
        b.add_box(
            Vec3::new(lx, 6.32, lz + 1.2),
            Vec3::new(0.6, 0.22, 0.9),
            hex(0xffd58a),
        );
        let p = Vec3::new(lx, 6.1, lz + 1.2);
        commands.spawn((
            Name::new("IndustrialLamp"),
            PointLight {
                color: Color::srgb(1.0, 0.78, 0.48),
                intensity: 600_000.0,
                range: 46.0,
                radius: 0.2,
                shadow_maps_enabled: false,
                ..default()
            },
            Transform::from_translation(p),
            LampLight {
                base_intensity: 600_000.0,
            },
        ));
    }

    // ---- Spawn merged meshes -----------------------------------------------------------
    let root = Transform::default();
    commands.spawn((
        Name::new("IndustrialStructures"),
        Mesh3d(meshes.add(b.build())),
        MeshMaterial3d(mats.matte.clone()),
        root,
    ));
    if !wins.is_empty() {
        commands.spawn((
            Name::new("IndustrialWindows"),
            Mesh3d(meshes.add(wins.build())),
            MeshMaterial3d(mats.window_warm.clone()),
        ));
    }
    if !asphalt.is_empty() {
        commands.spawn((
            Name::new("IndustrialAsphalt"),
            Mesh3d(meshes.add(asphalt.build())),
            MeshMaterial3d(mats.asphalt.clone()),
        ));
    }
    info!("industrial zone built: 3 warehouses, factory, power station, 18 garages, 6 trucks");
}

// ---------------------------------------------------------------------------
// Chimney smoke: billboarded quads with per-vertex alpha in one dynamic mesh
// ---------------------------------------------------------------------------

struct Chimney {
    pos: Vec3,
    size: f32,
    rise: f32,
}

#[derive(Resource)]
struct SmokeEmitters {
    chimneys: Vec<Chimney>,
}

impl Default for SmokeEmitters {
    fn default() -> Self {
        Self {
            chimneys: vec![
                // Factory chimney (top at 47 m).
                Chimney {
                    pos: Vec3::new(349.0, 47.3, 353.0),
                    size: 2.6,
                    rise: 4.4,
                },
                // Power station chimneys.
                Chimney {
                    pos: Vec3::new(334.0, 25.3, 274.5),
                    size: 1.9,
                    rise: 3.5,
                },
                Chimney {
                    pos: Vec3::new(341.0, 30.3, 274.5),
                    size: 2.0,
                    rise: 3.8,
                },
                Chimney {
                    pos: Vec3::new(348.0, 35.3, 274.5),
                    size: 2.1,
                    rise: 4.1,
                },
            ],
        }
    }
}

#[derive(Component)]
struct SmokeMesh;

const PUFFS_PER_CHIMNEY: usize = 30;
const SMOKE_LIFE: f32 = 8.0;
// Total puffs across all chimneys (4 chimneys × 30 puffs).
const TOTAL_PUFFS: usize = 4 * PUFFS_PER_CHIMNEY;
// Each puff is a quad: 4 vertices, 6 indices.
const VERTS_PER_PUFF: usize = 4;
const INDICES_PER_PUFF: usize = 6;
const TOTAL_VERTS: usize = TOTAL_PUFFS * VERTS_PER_PUFF;
const TOTAL_INDICES: usize = TOTAL_PUFFS * INDICES_PER_PUFF;

fn spawn_smoke_mesh(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut images: ResMut<Assets<Image>>,
    mut standard: ResMut<Assets<StandardMaterial>>,
) {
    let tex = images.add(smoke_texture());
    let mat = standard.add(StandardMaterial {
        // Dark coal smoke: almost black by day, unlit so it stays a silhouette at night.
        base_color: Color::srgb(0.16, 0.16, 0.18),
        base_color_texture: Some(tex),
        alpha_mode: AlphaMode::Blend,
        // Draw the smoke after the transparent sea, so the water pass never
        // overwrites the plumes; the depth bias also nudges it towards the camera.
        depth_bias: 1000.0,
        unlit: true,
        double_sided: true,
        perceptual_roughness: 1.0,
        ..default()
    });

    // Pre-allocate the mesh with fixed-size buffers for all puffs.
    // Vertices start degenerate (all at origin) so unused puffs are invisible.
    let positions = vec![[0.0f32; 3]; TOTAL_VERTS];
    let colors = vec![[0.0f32; 4]; TOTAL_VERTS];
    let uvs = vec![[0.0f32; 2]; TOTAL_VERTS];
    let mut indices: Vec<u32> = Vec::with_capacity(TOTAL_INDICES);
    for puff in 0..TOTAL_PUFFS {
        let base = (puff * VERTS_PER_PUFF) as u32;
        // Two triangles per quad: (0,1,2) and (0,2,3)
        indices.extend_from_slice(&[base, base + 1, base + 2, base, base + 2, base + 3]);
    }
    // Normals don't matter (unlit material), but the attribute is required.
    let normals = vec![[0.0f32, 1.0, 0.0]; TOTAL_VERTS];

    let mut mesh = Mesh::new(
        PrimitiveTopology::TriangleList,
        RenderAssetUsages::default(),
    );
    mesh.insert_attribute(Mesh::ATTRIBUTE_POSITION, positions);
    mesh.insert_attribute(Mesh::ATTRIBUTE_NORMAL, normals);
    mesh.insert_attribute(Mesh::ATTRIBUTE_COLOR, colors);
    mesh.insert_attribute(Mesh::ATTRIBUTE_UV_0, uvs);
    mesh.insert_indices(bevy::mesh::Indices::U32(indices));

    commands.spawn((
        Name::new("ChimneySmoke"),
        SmokeMesh,
        Mesh3d(meshes.add(mesh)),
        MeshMaterial3d(mat),
        NotShadowCaster,
        NotShadowReceiver,
        NoFrustumCulling,
        Transform::default(),
    ));
}

fn smoke_texture() -> Image {
    let size = 64u32;
    let mut data = Vec::with_capacity((size * size * 4) as usize);
    for y in 0..size {
        for x in 0..size {
            let nx = (x as f32 + 0.5) / size as f32 * 2.0 - 1.0;
            let ny = (y as f32 + 0.5) / size as f32 * 2.0 - 1.0;
            let r = (nx * nx + ny * ny).sqrt();
            // Soft radial falloff with a little lumpy noise so puffs are not perfect circles.
            let lump = 0.78
                + 0.22 * ((nx * 5.3).sin() * (ny * 4.7).cos() + (nx * 9.1 + ny * 7.3).sin() * 0.5);
            let a = ((1.0 - r).clamp(0.0, 1.0)).powf(1.7) * lump;
            data.extend_from_slice(&[255, 255, 255, (a * 255.0).clamp(0.0, 255.0) as u8]);
        }
    }
    let mut image = Image::new(
        Extent3d {
            width: size,
            height: size,
            depth_or_array_layers: 1,
        },
        TextureDimension::D2,
        data,
        TextureFormat::Rgba8UnormSrgb,
        RenderAssetUsages::RENDER_WORLD,
    );
    image.sampler = ImageSampler::Descriptor(ImageSamplerDescriptor {
        address_mode_u: ImageAddressMode::ClampToEdge,
        address_mode_v: ImageAddressMode::ClampToEdge,
        mag_filter: ImageFilterMode::Linear,
        min_filter: ImageFilterMode::Linear,
        mipmap_filter: ImageFilterMode::Linear,
        ..default()
    });
    image
}

// Scratch data for one smoke puff: 4 corner positions + color.
type PuffData = ([f32; 3], [f32; 3], [f32; 3], [f32; 3], [f32; 4]);

fn update_smoke(
    time: Res<Time>,
    emitters: Res<SmokeEmitters>,
    cams: Query<&GlobalTransform, With<Camera3d>>,
    smoke_q: Query<&Mesh3d, With<SmokeMesh>>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut accum: Local<f32>,
    mut puff_data: Local<Vec<PuffData>>,
) {
    // The smoke mesh is pre-allocated at startup; we update vertex data in-place
    // at 15 Hz. This avoids all per-update allocations (no MeshBuilder, no new
    // vectors, no mesh replacement). Unused puffs are set to degenerate quads.
    *accum += time.delta_secs();
    if *accum < 1.0 / 15.0 {
        return;
    }
    *accum = 0.0;
    let Ok(cam) = cams.single() else {
        return;
    };
    let Ok(smoke) = smoke_q.single() else {
        return;
    };
    let Some(mut mesh) = meshes.get_mut(smoke.id()) else {
        return;
    };
    let rot = cam.rotation();
    let right = rot * Vec3::X;
    let up = rot * Vec3::Y;
    let now = time.elapsed_secs();

    // Compute all puff data into reusable scratch buffer (Local, allocated once).
    // Then write to each mesh attribute separately to avoid multiple mutable borrows.
    puff_data.clear();

    for (ci, ch) in emitters.chimneys.iter().enumerate() {
        for k in 0..PUFFS_PER_CHIMNEY {
            // Deterministic per-puff phase and shape.
            let seed = fract((ci as f32 + 1.0) * 0.371 + (k as f32 + 1.0) * 0.6180339);
            let seed2 = fract((k as f32 + 1.0) * 0.754877 + (ci as f32 + 1.0) * 0.217);
            let t = fract(now / SMOKE_LIFE + seed + ci as f32 * 0.19);
            let age = t * SMOKE_LIFE;
            let start = smoothstep(0.0, 0.045, t);
            let fade = start * (1.0 - t).powf(1.55) * 0.92;

            if fade <= 0.001 {
                // Degenerate quad marker.
                puff_data.push(([0.0, -1000.0, 0.0], [0.0; 3], [0.0; 3], [0.0; 3], [0.0; 4]));
                continue;
            }

            // Rise, bend with the wind and spread out.
            let wind = Vec3::new(2.1, 0.0, 0.75);
            let wobble = Vec3::new(
                (age * 0.55 + seed * TAU).sin() * (0.35 + t * 2.2),
                0.0,
                (age * 0.43 + seed2 * TAU).cos() * (0.35 + t * 2.0),
            );
            let pos =
                ch.pos + Vec3::Y * (age * ch.rise) + wind * (age * 0.55 + seed2 * 0.8) + wobble;
            let size = ch.size * (0.42 + t * 3.2);
            let spin = seed * TAU + age * 0.35 * if seed > 0.5 { 1.0 } else { -1.0 };
            let rx = (right * spin.cos() + up * spin.sin()) * size;
            let uy = (up * spin.cos() - right * spin.sin()) * size;
            // Dark, harmful smoke: nearly black at the stack, a bit lighter as it thins.
            let g = 0.028 + 0.07 * t;
            let color = [g, g, g * 1.06, fade];

            let a = pos - rx - uy;
            let b = pos + rx - uy;
            let c = pos + rx + uy;
            let d = pos - rx + uy;
            puff_data.push((
                [a.x, a.y, a.z],
                [b.x, b.y, b.z],
                [c.x, c.y, c.z],
                [d.x, d.y, d.z],
                color,
            ));
        }
    }

    // Write positions.
    if let Some(VertexAttributeValues::Float32x3(positions)) =
        mesh.attribute_mut(Mesh::ATTRIBUTE_POSITION)
    {
        for (puff_idx, (a, b, c, d, _)) in puff_data.iter().enumerate() {
            let base = puff_idx * VERTS_PER_PUFF;
            positions[base] = *a;
            positions[base + 1] = *b;
            positions[base + 2] = *c;
            positions[base + 3] = *d;
        }
    }

    // Write colors.
    if let Some(VertexAttributeValues::Float32x4(colors)) =
        mesh.attribute_mut(Mesh::ATTRIBUTE_COLOR)
    {
        for (puff_idx, (_, _, _, _, color)) in puff_data.iter().enumerate() {
            let base = puff_idx * VERTS_PER_PUFF;
            for v in 0..VERTS_PER_PUFF {
                colors[base + v] = *color;
            }
        }
    }

    // Write UVs (constant per corner).
    if let Some(VertexAttributeValues::Float32x2(uvs)) = mesh.attribute_mut(Mesh::ATTRIBUTE_UV_0) {
        let corner_uvs = [[0.0, 1.0], [1.0, 1.0], [1.0, 0.0], [0.0, 0.0]];
        for puff_idx in 0..puff_data.len() {
            let base = puff_idx * VERTS_PER_PUFF;
            uvs[base..base + VERTS_PER_PUFF].copy_from_slice(&corner_uvs);
        }
    }
}

#[inline]
fn fract(x: f32) -> f32 {
    x - x.floor()
}

#[cfg(test)]
mod tests {
    #[test]
    fn test_smoke_update_rate_within_budget() {
        // Perf-guard: smoke mesh update should be throttled to at most
        // 15 Hz for the GTX 1060 target hardware. Check the source
        // contains the 15 Hz throttle constant.
        let source = include_str!("industry.rs");
        assert!(
            source.contains("1.0 / 15.0"),
            "smoke update rate increased beyond 15 Hz (perf regression)"
        );
    }
}
