//! Street furniture and small architecture: lamps (with real point lights),
//! benches, fountains, fences, hedges, the garden rotunda and flower beds.
//!
//! All static parts are merged into a handful of vertex-coloured meshes:
//! one "matte" mesh, one per emissive material (warm/cool lamp glass), the
//! fountain water surfaces and the fountain jets.

use bevy::prelude::*;
use std::f32::consts::{FRAC_PI_2, TAU};

use crate::city::materials::CityMaterials;
use crate::city::mesh_builder::{MeshBuilder, yaw_local_x};
use crate::config::DEFAULT_SEED;
use crate::plan::*;
use crate::util::color::{hex, mix, palette::*, shade};
use crate::util::rng::Rng;

/// Marker for point lights owned by lamps (dimmed/brightened by the day-night
/// system according to the current lamp factor).
#[derive(Component)]
pub struct LampLight {
    pub base_intensity: f32,
}

const WARM_LIGHT: Color = Color::srgb(1.0, 0.78, 0.5);
const COOL_LIGHT: Color = Color::srgb(0.78, 0.88, 1.0);

pub fn spawn_props(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mats: Res<CityMaterials>,
    plan: Res<CityPlan>,
    root: Res<crate::island::CityRoot>,
) {
    let root = root.0;
    let mut matte = MeshBuilder::new();
    let mut warm = MeshBuilder::new();
    let mut cool = MeshBuilder::new();
    let mut pool = MeshBuilder::new();
    let mut jet = MeshBuilder::new();

    // ---- Lamps ---------------------------------------------------------------
    for (i, lamp) in plan.lamps.iter().enumerate() {
        let top = add_lamp(&mut matte, &mut warm, &mut cool, lamp);
        if lamp.casts_light {
            let (intensity, color, range) = light_params(lamp.kind);
            commands.spawn((
                Name::new("LampLight"),
                PointLight {
                    color,
                    intensity,
                    range,
                    radius: 0.18,
                    shadow_maps_enabled: false,
                    ..default()
                },
                Transform::from_translation(top),
                LampLight {
                    base_intensity: intensity,
                },
                ChildOf(root),
            ));
        }
        let _ = i;
    }

    // ---- Benches -------------------------------------------------------------
    let bench_wood = build_bench_proto(WOOD, WOOD_DARK);
    let bench_wood_light = build_bench_proto(hex(0xa87246), hex(0x6d4a2d));
    let bench_wood_dark = build_bench_proto(hex(0x6f4a2f), hex(0x4a3020));
    for (i, bench) in plan.benches.iter().enumerate() {
        let proto = match i % 3 {
            0 => &bench_wood,
            1 => &bench_wood_light,
            _ => &bench_wood_dark,
        };
        let m = Mat4::from_rotation_translation(
            Quat::from_rotation_y(bench.yaw),
            Vec3::new(bench.pos.x, 0.13, bench.pos.y),
        );
        matte.append_transformed(proto, m);
    }

    // ---- Fountains -----------------------------------------------------------
    for fountain in &plan.fountains {
        add_fountain(&mut matte, &mut pool, &mut jet, &mut warm, fountain);
    }

    // ---- Ponds ---------------------------------------------------------------
    for pond_spec in &plan.ponds {
        add_pond(&mut matte, pond_spec);
        // Spawn pond water as a separate flat cylinder entity (add_disc meshes from
        // MeshBuilder do not render as standalone entities in Bevy 0.20.1 —
        // a known issue we worked around; see AI_CONTEXT.md).
        let world_x = crate::island::CITY_X + crate::island::CITY_SCALE * pond_spec.pos.x;
        let world_z = crate::island::CITY_Z + crate::island::CITY_SCALE * pond_spec.pos.y;
        let world_y = crate::island::CITY_SCALE * pond_spec.water_y;
        let water_radius = (pond_spec.radius - 0.15) * crate::island::CITY_SCALE;
        let water_mesh = meshes.add(bevy::prelude::Cylinder::new(water_radius, 0.05));
        commands.spawn((
            Name::new("PondWater"),
            Mesh3d(water_mesh),
            MeshMaterial3d(mats.pool_water.clone()),
            Transform::from_xyz(world_x, world_y, world_z),
        ));
    }

    // ---- Pickets fences -------------------------------------------------------
    for (i, fence) in plan.fences.iter().enumerate() {
        add_fence(&mut matte, fence, i);
    }

    // ---- Hedges ----------------------------------------------------------------
    for hedge in &plan.hedges {
        add_hedge(&mut matte, hedge);
    }

    // ---- Rotunda (garden gazebo) ------------------------------------------------
    for rot in &plan.rotundas {
        add_rotunda(&mut matte, &mut warm, rot);
    }

    // ---- Flower beds -------------------------------------------------------------
    for (i, bed) in plan.flower_beds.iter().enumerate() {
        add_flower_bed(&mut matte, bed, i);
    }

    // ---- Statues ------------------------------------------------------------------
    for statue in &plan.statues {
        add_statue(&mut matte, statue);
    }

    // ---- Slum junk: rusty garages, dumpsters, garbage heaps -------------------------
    for junk in &plan.junk {
        add_junk(&mut matte, junk);
    }

    // ---- Spawn merged meshes -----------------------------------------------------
    spawn_mesh(
        &mut commands,
        &mut meshes,
        &mut matte,
        &mats.matte,
        "PropsMatte",
        root,
    );
    spawn_mesh(
        &mut commands,
        &mut meshes,
        &mut warm,
        &mats.lamp_glow,
        "PropsLampGlow",
        root,
    );
    spawn_mesh(
        &mut commands,
        &mut meshes,
        &mut cool,
        &mats.lamp_cool,
        "PropsLampCool",
        root,
    );
    spawn_mesh(
        &mut commands,
        &mut meshes,
        &mut pool,
        &mats.pool_water,
        "FountainWater",
        root,
    );
    spawn_mesh(
        &mut commands,
        &mut meshes,
        &mut jet,
        &mats.jet,
        "FountainJets",
        root,
    );
}

fn spawn_mesh(
    commands: &mut Commands,
    meshes: &mut Assets<Mesh>,
    b: &mut MeshBuilder,
    mat: &Handle<StandardMaterial>,
    name: &'static str,
    root: Entity,
) {
    if b.is_empty() {
        return;
    }
    let owned = std::mem::take(b);
    commands.spawn((
        Name::new(name),
        Mesh3d(meshes.add(owned.build())),
        MeshMaterial3d(mat.clone()),
        ChildOf(root),
    ));
}

fn light_params(kind: LampKind) -> (f32, Color, f32) {
    match kind {
        LampKind::Boulevard => (520_000.0, WARM_LIGHT, 28.0),
        LampKind::Square => (460_000.0, WARM_LIGHT, 28.0),
        LampKind::Street => (480_000.0, WARM_LIGHT, 30.0),
        LampKind::Bridge => (360_000.0, WARM_LIGHT, 22.0),
        LampKind::Promenade => (320_000.0, WARM_LIGHT, 22.0),
        LampKind::Park => (300_000.0, WARM_LIGHT, 22.0),
        LampKind::Garden => (250_000.0, WARM_LIGHT, 18.0),
        LampKind::Suburb => (170_000.0, WARM_LIGHT, 16.0),
        LampKind::Business => (560_000.0, COOL_LIGHT, 30.0),
    }
}

// ---------------------------------------------------------------------------
// Lamps
// ---------------------------------------------------------------------------

/// Adds a lamp post at `spec.pos`; returns the world position of its light.
fn add_lamp(
    matte: &mut MeshBuilder,
    warm: &mut MeshBuilder,
    cool: &mut MeshBuilder,
    spec: &LampSpec,
) -> Vec3 {
    let p = Vec3::new(spec.pos.x, 0.04, spec.pos.y);
    let h = spec.kind.height();
    let pole = LAMP_POLE;
    let dark = hex(0x1b2320);

    if spec.kind == LampKind::Business {
        // Modern rectangular post with a horizontal cool-white LED bar.
        let steel = hex(0x3a444d);
        matte.add_box(
            p + Vec3::new(0.0, 0.22, 0.0),
            Vec3::new(0.52, 0.44, 0.52),
            hex(0x555e66),
        );
        matte.add_box(
            p + Vec3::new(0.0, h * 0.5, 0.0),
            Vec3::new(0.17, h, 0.17),
            steel,
        );
        // Vertical light slit on the post.
        cool.add_box(
            p + Vec3::new(0.0, h * 0.45, 0.0),
            Vec3::new(0.07, h * 0.55, 0.2),
            Color::WHITE,
        );
        // Lamp head: housing + glowing underside bar.
        let hy = p.y + h;
        matte.add_box(
            Vec3::new(p.x, hy + 0.06, p.z),
            Vec3::new(1.7, 0.14, 0.42),
            steel,
        );
        matte.add_box(
            Vec3::new(p.x, hy + 0.17, p.z),
            Vec3::new(1.5, 0.1, 0.3),
            hex(0x2b333a),
        );
        cool.add_box(
            Vec3::new(p.x, hy - 0.03, p.z),
            Vec3::new(1.42, 0.1, 0.28),
            Color::WHITE,
        );
        return Vec3::new(p.x, hy - 0.35, p.z);
    }

    // Classical cast-iron post.
    let pole_top = h - 0.55;
    matte.add_frustum(p, 0.3, 0.24, 0.55, 10, pole, true);
    matte.add_frustum(
        p + Vec3::new(0.0, 0.55, 0.0),
        0.2,
        0.13,
        0.16,
        10,
        dark,
        true,
    );
    matte.add_frustum(
        p + Vec3::new(0.0, 0.71, 0.0),
        0.115,
        0.075,
        pole_top - 0.71,
        8,
        pole,
        false,
    );
    // Decorative collar under the lantern.
    matte.add_frustum(
        p + Vec3::new(0.0, pole_top - 0.08, 0.0),
        0.12,
        0.2,
        0.12,
        10,
        dark,
        true,
    );
    matte.add_frustum(
        p + Vec3::new(0.0, pole_top + 0.04, 0.0),
        0.2,
        0.1,
        0.1,
        10,
        dark,
        true,
    );

    let double_arm = matches!(spec.kind, LampKind::Boulevard | LampKind::Bridge);
    let arm_half = match spec.kind {
        LampKind::Boulevard => 0.86,
        LampKind::Bridge => 0.5,
        _ => 0.0,
    };
    let head_y = p.y + pole_top + 0.12;
    let mut heads: Vec<f32> = Vec::new();
    if double_arm {
        matte.add_box(
            Vec3::new(p.x, head_y + 0.32, p.z),
            Vec3::new(arm_half * 2.0 + 0.3, 0.08, 0.08),
            dark,
        );
        // Small scroll braces.
        for s in [-1.0f32, 1.0f32] {
            matte.add_box(
                Vec3::new(p.x + s * arm_half * 0.5, head_y + 0.14, p.z),
                Vec3::new(arm_half * 0.5, 0.05, 0.05),
                dark,
            );
        }
        heads.push(-arm_half);
        heads.push(arm_half);
    } else {
        heads.push(0.0);
    }

    let head_scale = match spec.kind {
        LampKind::Square | LampKind::Street => 1.15,
        LampKind::Park | LampKind::Garden | LampKind::Suburb => 0.92,
        _ => 1.0,
    };
    for &dx in &heads {
        let hx = p.x + dx;
        let gy = head_y + 0.02;
        // Glowing glass: a faceted lantern body.
        warm.add_octahedron(
            Vec3::new(hx, gy, p.z),
            0.23 * head_scale,
            0.34 * head_scale,
            Color::WHITE,
        );
        // Suspension stem.
        matte.add_box(
            Vec3::new(hx, gy + 0.42 * head_scale, p.z),
            Vec3::new(0.07, 0.2, 0.07),
            dark,
        );
        // Cap roof.
        matte.add_frustum(
            Vec3::new(hx, gy + 0.3 * head_scale, p.z),
            0.36 * head_scale,
            0.04,
            0.22 * head_scale,
            8,
            dark,
            false,
        );
        // Bottom finial.
        matte.add_octahedron(Vec3::new(hx, gy - 0.38 * head_scale, p.z), 0.08, 0.1, dark);
        // Thin cage bars (4 verticals) to give the lantern structure.
        for k in 0..4 {
            let a = k as f32 * FRAC_PI_2 + FRAC_PI_2 * 0.5;
            matte.add_box(
                Vec3::new(
                    hx + a.cos() * 0.16 * head_scale,
                    gy,
                    p.z + a.sin() * 0.16 * head_scale,
                ),
                Vec3::new(0.035, 0.5 * head_scale, 0.035),
                dark,
            );
        }
    }

    if double_arm {
        Vec3::new(p.x, head_y + 0.05, p.z)
    } else {
        Vec3::new(p.x, head_y - 0.1, p.z)
    }
}

// ---------------------------------------------------------------------------
// Benches
// ---------------------------------------------------------------------------

/// Bench prototype in local space: faces +Z, origin at ground centre.
fn build_bench_proto(wood: Color, wood_dark: Color) -> MeshBuilder {
    let mut b = MeshBuilder::new();
    let iron = STEEL_DARK;
    let len = 1.9f32;
    // Cast iron side frames (legs + back support + armrest).
    for s in [-1.0f32, 1.0f32] {
        let x = s * 0.78;
        b.add_box(Vec3::new(x, 0.23, 0.16), Vec3::new(0.07, 0.46, 0.07), iron);
        b.add_box(Vec3::new(x, 0.23, -0.2), Vec3::new(0.07, 0.46, 0.07), iron);
        b.add_box(Vec3::new(x, 0.43, -0.02), Vec3::new(0.08, 0.07, 0.55), iron);
        // Back upright, slightly leaning back.
        b.add_box_rot(
            Vec3::new(x, 0.72, -0.27),
            Vec3::new(0.07, 0.62, 0.07),
            0.12,
            iron,
        );
        // Armrest.
        b.add_box(Vec3::new(x, 0.66, 0.0), Vec3::new(0.09, 0.06, 0.5), iron);
        b.add_box(Vec3::new(x, 0.57, 0.22), Vec3::new(0.06, 0.2, 0.06), iron);
    }
    // Seat slats (4), along X.
    for k in 0..4 {
        let z = -0.17 + k as f32 * 0.13;
        b.add_box(Vec3::new(0.0, 0.49, z), Vec3::new(len, 0.045, 0.1), wood);
    }
    // Back slats (3), leaning slightly back.
    for k in 0..3 {
        let y = 0.63 + k as f32 * 0.15;
        let z = -0.27 - k as f32 * 0.02;
        b.add_box_rot(
            Vec3::new(0.0, y, z),
            Vec3::new(len, 0.11, 0.04),
            0.12,
            if k == 2 { wood_dark } else { wood },
        );
    }
    b
}

// ---------------------------------------------------------------------------
// Fountains
// ---------------------------------------------------------------------------

#[allow(clippy::too_many_arguments)]
fn add_ring_wall(
    b: &mut MeshBuilder,
    center: Vec2,
    radius: f32,
    y0: f32,
    y1: f32,
    segments: u32,
    inward: bool,
    color: Color,
) {
    let seg = segments.max(6);
    for i in 0..seg {
        let a0 = i as f32 / seg as f32 * TAU;
        let a1 = (i + 1) as f32 / seg as f32 * TAU;
        let (s0, c0) = a0.sin_cos();
        let (s1, c1) = a1.sin_cos();
        let p = |c: f32, s: f32, y: f32| Vec3::new(center.x + c * radius, y, center.y + s * radius);
        if inward {
            b.add_quad(
                p(c1, s1, y0),
                p(c1, s1, y1),
                p(c0, s0, y1),
                p(c0, s0, y0),
                color,
            );
        } else {
            b.add_quad(
                p(c0, s0, y0),
                p(c0, s0, y1),
                p(c1, s1, y1),
                p(c1, s1, y0),
                color,
            );
        }
    }
}

fn add_fountain(
    matte: &mut MeshBuilder,
    pool: &mut MeshBuilder,
    jet: &mut MeshBuilder,
    warm: &mut MeshBuilder,
    f: &FountainSpec,
) {
    let c = f.pos;
    let r = f.radius;
    let k = (r / 8.0).clamp(0.42, 1.0);
    let stone = hex(0xd4c9b4);
    let stone_dark = hex(0xb3a58e);
    let stone_light = hex(0xe6dcc8);
    let floor_y = 0.20;
    let top_y = 0.82;

    // Basin wall: outer face, top coping, inner face.
    add_ring_wall(matte, c, r, floor_y, top_y, 40, false, stone_dark);
    matte.add_ring(
        Vec3::new(c.x, top_y, c.y),
        r - 0.48,
        r + 0.02,
        40,
        stone_light,
        true,
    );
    add_ring_wall(matte, c, r - 0.48, 0.5, top_y, 40, true, stone);
    // Decorative bead around the outer face.
    matte.add_ring(
        Vec3::new(c.x, top_y - 0.22, c.y),
        r - 0.02,
        r + 0.1,
        40,
        stone,
        true,
    );
    add_ring_wall(
        matte,
        c,
        r + 0.1,
        top_y - 0.34,
        top_y - 0.2,
        40,
        false,
        stone,
    );
    add_ring_wall(
        matte,
        c,
        r + 0.1,
        top_y - 0.06,
        top_y - 0.2,
        40,
        false,
        shade(stone, 0.85),
    );
    // Basin floor + water.
    let water_y = 0.6;
    let water_r = r - 0.46;
    matte.add_disc(
        Vec3::new(c.x, floor_y + 0.01, c.y),
        water_r + 0.05,
        36,
        hex(0x2f6f7a),
        true,
    );
    pool.add_disc(
        Vec3::new(c.x, water_y, c.y),
        water_r,
        40,
        Color::WHITE,
        true,
    );

    // Central pedestal.
    let ped_r = 0.55 + 0.35 * k;
    let ped_h = if f.tiers >= 3 { 1.5 } else { 1.15 };
    matte.add_frustum(
        Vec3::new(c.x, floor_y, c.y),
        ped_r + 0.25,
        ped_r + 0.15,
        0.35,
        14,
        stone_dark,
        true,
    );
    matte.add_frustum(
        Vec3::new(c.x, floor_y + 0.35, c.y),
        ped_r,
        ped_r * 0.82,
        ped_h - 0.35,
        14,
        stone,
        true,
    );

    // Tier bowls: (top radius, bowl height, base y).
    let mut bowls: Vec<(f32, f32, f32)> = Vec::new();
    let first_y = floor_y + ped_h;
    match f.tiers {
        1 => {
            bowls.push((1.9 * k + 0.35, 0.46, first_y));
        }
        2 => {
            bowls.push((2.1 * k + 0.4, 0.5, first_y));
            let y2 = first_y + 0.5 + 0.85;
            add_stem(matte, c, y2 - 0.85, 0.85, 0.34 * k + 0.15, stone);
            bowls.push((1.15 * k + 0.32, 0.38, y2));
        }
        _ => {
            bowls.push((2.9 * k + 0.5, 0.56, first_y));
            let y2 = first_y + 0.56 + 0.95;
            add_stem(matte, c, y2 - 0.95, 0.95, 0.42 * k + 0.16, stone);
            bowls.push((1.9 * k + 0.4, 0.46, y2));
            let y3 = y2 + 0.46 + 0.85;
            add_stem(matte, c, y3 - 0.85, 0.85, 0.3 * k + 0.13, stone);
            bowls.push((1.05 * k + 0.3, 0.36, y3));
        }
    }

    for (i, &(rt, bh, by)) in bowls.iter().enumerate() {
        let rb = (rt * 0.22).max(0.24);
        // Underside (inverted frustum look) + upper shell.
        matte.add_frustum(Vec3::new(c.x, by, c.y), rb, rt, bh, 24, stone, false);
        matte.add_ring(
            Vec3::new(c.x, by + bh, c.y),
            rt - 0.14,
            rt + 0.03,
            28,
            stone_light,
            true,
        );
        add_ring_wall(
            matte,
            c,
            rt - 0.14,
            by + bh - 0.12,
            by + bh,
            28,
            true,
            stone_dark,
        );
        // Water in the bowl.
        let wy = by + bh - 0.07;
        pool.add_disc(Vec3::new(c.x, wy, c.y), rt - 0.12, 24, Color::WHITE, true);
        // Central jet column rising from this bowl.
        let col_h = match i {
            0 => 1.15,
            1 => 0.95,
            _ => 1.4,
        };
        let col_r = 0.05 + 0.035 * k + 0.02 * (bowls.len() - i) as f32;
        jet.add_frustum(
            Vec3::new(c.x, wy, c.y),
            col_r * 1.6,
            col_r * 0.45,
            col_h,
            6,
            Color::WHITE,
            false,
        );
        jet.add_octahedron(
            Vec3::new(c.x, wy + col_h + 0.06, c.y),
            col_r * 1.5,
            col_r * 2.0,
            Color::WHITE,
        );

        // Arcing water strands from the rim: fall to the next bowl down or the basin.
        let (drop_to, spread) = if i + 1 < bowls.len() {
            (by - bowls[i + 1].2 - bowls[i + 1].1 + 0.08, rt * 0.52 + 0.3)
        } else {
            (wy - water_y - 0.05, rt * 0.62 + 0.5)
        };
        let arcs = if i + 1 == bowls.len() { 12 } else { 10 };
        let rise = 0.42 + 0.18 * k;
        for a in 0..arcs {
            let ang = a as f32 / arcs as f32 * TAU + i as f32 * 0.3;
            let (s, co) = ang.sin_cos();
            let dir = Vec2::new(co, s);
            let start = Vec2::new(c.x + dir.x * (rt - 0.14), c.y + dir.y * (rt - 0.14));
            let steps = 8;
            for step in 1..=steps {
                let t = step as f32 / steps as f32;
                let out = spread * t.powf(1.25);
                let y = wy - drop_to * t * t + rise * 4.0 * t * (1.0 - t);
                let pos = Vec3::new(start.x + dir.x * out, y, start.y + dir.y * out);
                let rr = 0.055 * (1.0 - 0.45 * t);
                jet.add_octahedron(pos, rr, rr * 1.7, Color::WHITE);
            }
        }
    }

    // Soft uplights at the base for evening drama.
    let n_lights = if r > 6.0 { 6 } else { 4 };
    for i in 0..n_lights {
        let a = i as f32 / n_lights as f32 * TAU + 0.3;
        let lp = Vec3::new(c.x + a.cos() * (r + 0.1), 0.35, c.y + a.sin() * (r + 0.1));
        warm.add_octahedron(lp, 0.09, 0.1, Color::WHITE);
    }
}

/// Decorative pond: raised stone basin holding water above ground level.
/// Water surface is spawned separately as a flat cuboid (see spawn_props).
fn add_pond(matte: &mut MeshBuilder, p: &PondSpec) {
    let c = p.pos;
    let r = p.radius;
    let water_y = p.water_y;
    let rim_y = water_y + 0.25; // top of the stone rim, above water
    let bed_y = water_y - p.depth;

    let stone = hex(0x8a7a68);
    let stone_dark = hex(0x6b5d4a);
    let stone_light = hex(0xa89880);

    // Outer stone wall: from ground (y=0) up to the rim.
    add_ring_wall(matte, c, r + 0.6, 0.0, rim_y, 36, false, stone_dark);
    // Top coping ring.
    matte.add_ring(
        Vec3::new(c.x, rim_y, c.y),
        r - 0.1,
        r + 0.65,
        36,
        stone_light,
        true,
    );
    // Inner wall: from the bed up to the rim (holds the water).
    add_ring_wall(matte, c, r - 0.1, bed_y, rim_y, 36, true, stone);

    // Pond bed: dark silt disc at the bottom.
    matte.add_disc(
        Vec3::new(c.x, bed_y, c.y),
        r - 0.15,
        32,
        hex(0x2a3a2a),
        true,
    );

    // A few stones around the outer rim for a natural look.
    for i in 0..10 {
        let a = i as f32 / 10.0 * TAU + 0.4;
        let sr = r + 0.8 + (i % 3) as f32 * 0.15;
        let sp = Vec3::new(c.x + a.cos() * sr, 0.15, c.y + a.sin() * sr);
        matte.add_octahedron(sp, 0.22 + (i % 2) as f32 * 0.08, 0.15, stone);
    }
}

fn add_stem(matte: &mut MeshBuilder, c: Vec2, y0: f32, h: f32, r: f32, color: Color) {
    matte.add_frustum(Vec3::new(c.x, y0, c.y), r, r * 0.85, h, 14, color, true);
    matte.add_frustum(
        Vec3::new(c.x, y0 + h * 0.35, c.y),
        r * 1.3,
        r * 1.3,
        0.12,
        14,
        shade(color, 0.9),
        true,
    );
}

// ---------------------------------------------------------------------------
// Fences & hedges
// ---------------------------------------------------------------------------

fn add_fence(b: &mut MeshBuilder, fence: &FenceSegment, seed: usize) {
    let d = fence.b - fence.a;
    let len = d.length();
    if len < 0.2 {
        return;
    }
    let dir = d / len;
    let yaw = yaw_local_x(dir.x, dir.y);
    let rot = Quat::from_rotation_y(yaw);
    let origin = Vec3::new(fence.a.x, 0.04, fence.a.y);
    let place = |x: f32, y: f32, z: f32| origin + rot * Vec3::new(x, y, z);
    let col = fence.color;
    let dark = shade(col, 0.86);

    // Posts every ~2.2 m.
    let n_posts = (len / 2.2).round().max(1.0) as i32;
    for i in 0..=n_posts {
        let x = len * i as f32 / n_posts as f32;
        b.add_box(place(x, 0.56, 0.0), Vec3::new(0.14, 1.12, 0.14), col);
        b.add_box(place(x, 1.16, 0.0), Vec3::new(0.19, 0.08, 0.19), dark);
    }
    // Rails.
    for y in [0.28f32, 0.86] {
        b.add_box_rot(
            origin + rot * Vec3::new(len * 0.5, y, 0.0),
            Vec3::new(len, 0.07, 0.055),
            yaw,
            dark,
        );
    }
    // Pickets.
    let step = 0.19f32;
    let n = (len / step) as i32;
    let picket_col = if seed.is_multiple_of(2) {
        col
    } else {
        mix(col, Color::WHITE, 0.12)
    };
    for i in 0..=n {
        let x = i as f32 * step;
        if x > len + 0.001 {
            break;
        }
        b.add_box(
            place(x, 0.58, 0.035),
            Vec3::new(0.075, 0.98, 0.03),
            picket_col,
        );
        b.add_octahedron(place(x, 1.075, 0.035), 0.055, 0.075, picket_col);
    }
}

fn add_hedge(b: &mut MeshBuilder, h: &HedgeSpec) {
    let d = h.b - h.a;
    let len = d.length();
    if len < 0.1 {
        return;
    }
    let dir = d / len;
    let yaw = yaw_local_x(dir.x, dir.y);
    let mid = (h.a + h.b) * 0.5;
    let y0 = 0.10;
    let c = h.color;
    b.add_box_rot(
        Vec3::new(mid.x, y0 + h.height * 0.5, mid.y),
        Vec3::new(len + h.width, h.height, h.width),
        yaw,
        c,
    );
    // Slightly lighter top and darker foot for a clipped, sunlit look.
    b.add_box_rot(
        Vec3::new(mid.x, y0 + h.height - 0.03, mid.y),
        Vec3::new(len + h.width - 0.12, 0.1, h.width - 0.12),
        yaw,
        shade(c, 1.18),
    );
    b.add_box_rot(
        Vec3::new(mid.x, y0 + 0.1, mid.y),
        Vec3::new(len + h.width + 0.05, 0.2, h.width + 0.05),
        yaw,
        shade(c, 0.8),
    );
}

// ---------------------------------------------------------------------------
// Rotunda (gazebo)
// ---------------------------------------------------------------------------

fn add_rotunda(b: &mut MeshBuilder, warm: &mut MeshBuilder, r: &RotundaSpec) {
    let c = r.pos;
    let rad = r.radius;
    let stone = hex(0xd6cab3);
    let stone_dark = hex(0xb9ab93);
    let cream = hex(0xf1ead9);
    let roof = hex(0x3f7a5e);
    let roof_light = hex(0x5c9a77);
    let base_y = 0.10;
    let floor_y = base_y + 0.36;

    // Stepped circular plinth: two cylinders + ring step.
    b.add_cylinder(Vec3::new(c.x, base_y, c.y), rad + 0.35, 0.2, 28, stone_dark);
    b.add_cylinder(
        Vec3::new(c.x, base_y + 0.2, c.y),
        rad + 0.1,
        0.16,
        28,
        stone,
    );
    // Floor.
    b.add_disc(
        Vec3::new(c.x, floor_y + 0.005, c.y),
        rad - 0.2,
        28,
        hex(0xcbb893),
        true,
    );

    let col_n = 8;
    let col_ring = rad - 0.55;
    let col_h = 2.9f32;
    let ent_y = floor_y + col_h;

    // Columns with bases and capitals.
    for i in 0..col_n {
        let a = i as f32 / col_n as f32 * TAU + TAU / 16.0;
        let (s, co) = a.sin_cos();
        let px = c.x + co * col_ring;
        let pz = c.y + s * col_ring;
        b.add_box(
            Vec3::new(px, floor_y + 0.11, pz),
            Vec3::new(0.6, 0.22, 0.6),
            cream,
        );
        b.add_cylinder(
            Vec3::new(px, floor_y + 0.22, pz),
            0.19,
            col_h - 0.44,
            10,
            cream,
        );
        b.add_box(
            Vec3::new(px, ent_y - 0.11, pz),
            Vec3::new(0.58, 0.22, 0.58),
            cream,
        );
        // Lattice-like low railing between columns (skip two entrance gaps
        // aligned with the X axis).
        let a_next = (i as f32 + 1.0) / col_n as f32 * TAU + TAU / 16.0;
        let mid_a = (a + a_next) * 0.5;
        // Gaps where the path enters along ±Z (front/back of the gazebo).
        let gap = (mid_a - FRAC_PI_2).abs() < 0.45 || (mid_a + FRAC_PI_2).abs() < 0.45;
        if !gap {
            let (ms, mc) = mid_a.sin_cos();
            let seg_len = 2.0 * col_ring * (TAU / col_n as f32 * 0.5).sin();
            let mx = c.x + mc * (col_ring * (TAU / col_n as f32 * 0.5).cos());
            let mz = c.y + ms * (col_ring * (TAU / col_n as f32 * 0.5).cos());
            let yaw = FRAC_PI_2 - mid_a;
            for (ry, rh) in [(0.5f32, 0.1f32), (0.86, 0.08)] {
                b.add_box_rot(
                    Vec3::new(mx, floor_y + ry, mz),
                    Vec3::new(seg_len - 0.42, rh, 0.07),
                    yaw,
                    cream,
                );
            }
            let n_bal = (seg_len / 0.24) as i32;
            for k in 0..n_bal {
                let t = (k as f32 + 0.5) / n_bal as f32 - 0.5;
                let bx = mx + (mc * -t * seg_len) * 1.0;
                let bz = mz + (ms * -t * seg_len) * 1.0;
                b.add_box_rot(
                    Vec3::new(bx, floor_y + 0.68, bz),
                    Vec3::new(0.06, 0.42, 0.05),
                    yaw,
                    cream,
                );
            }
        }
    }

    // Entablature ring (solid drum so the underside is closed).
    b.add_cylinder(Vec3::new(c.x, ent_y, c.y), rad + 0.05, 0.52, 28, cream);
    b.add_cylinder(
        Vec3::new(c.x, ent_y + 0.52, c.y),
        rad + 0.32,
        0.16,
        28,
        stone,
    );
    // Inner ceiling.
    b.add_ring(
        Vec3::new(c.x, ent_y + 0.01, c.y),
        0.01,
        rad - 0.55,
        24,
        shade(cream, 0.9),
        false,
    );

    // Dome roof: a low copper-green dome on a short drum.
    let roof_y = ent_y + 0.68;
    b.add_cylinder(Vec3::new(c.x, roof_y, c.y), rad + 0.15, 0.4, 28, roof);
    b.add_ring(
        Vec3::new(c.x, roof_y + 0.42, c.y),
        rad - 0.7,
        rad + 0.18,
        28,
        roof_light,
        true,
    );
    let dome_r = rad + 0.12;
    b.add_dome(
        Vec3::new(c.x, roof_y + 0.42, c.y),
        dome_r,
        2.5 + rad * 0.12,
        28,
        7,
        roof,
        shade(roof_light, 1.12),
    );
    // Ribs on the dome (8 thin strips approximated with boxes standing on the roof surface).
    for i in 0..8 {
        let a = i as f32 / 8.0 * TAU;
        let (s, co) = a.sin_cos();
        for (t, seg_h) in [(0.25f32, 0.75f32), (0.62, 0.5), (0.88, 0.28)] {
            let rr = dome_r * (1.0 - t * t).sqrt() * 0.985;
            let yy = roof_y + 0.42 + (2.5 + rad * 0.12) * t;
            b.add_box_rot(
                Vec3::new(c.x + co * rr, yy, c.y + s * rr),
                Vec3::new(0.12, seg_h * 1.8, 0.12),
                FRAC_PI_2 - a,
                roof_light,
            );
        }
    }
    let top_y = roof_y + 0.42 + 2.5 + rad * 0.12;
    // Finial.
    b.add_cylinder(Vec3::new(c.x, top_y - 0.1, c.y), 0.16, 0.5, 8, GOLD);
    b.add_octahedron(Vec3::new(c.x, top_y + 0.56, c.y), 0.2, 0.28, GOLD);

    // A warm lantern hanging under the dome.
    let ly = ent_y - 0.35;
    warm.add_octahedron(Vec3::new(c.x, ly, c.y), 0.26, 0.34, Color::WHITE);
    b.add_cylinder(Vec3::new(c.x, ly + 0.3, c.y), 0.04, 0.55, 6, hex(0x2a2622));
    b.add_frustum(
        Vec3::new(c.x, ly + 0.22, c.y),
        0.34,
        0.05,
        0.2,
        8,
        hex(0x2a2622),
        false,
    );
}

// ---------------------------------------------------------------------------
// Flower beds
// ---------------------------------------------------------------------------

fn add_flower_bed(b: &mut MeshBuilder, bed: &FlowerBedSpec, seed: usize) {
    let mut rng = Rng::new(DEFAULT_SEED ^ ((seed as u64 + 1).wrapping_mul(0x9E37_79B9_7F4A_7C15)));
    let pal: Vec<Color> = FLOWER_PALETTES[bed.palette % FLOWER_PALETTES.len()]
        .iter()
        .map(|&v| hex(v))
        .collect();
    let soil = SOIL;
    let leaf_a = hex(0x3f7d34);
    let leaf_b = hex(0x5f9e46);
    let boxwood = hex(0x345f30);
    let boxwood_top = hex(0x4c7f42);

    let y0 = 0.08;
    let soil_y = 0.2;
    let rim_h = 0.36;
    let rim_w = 0.28;
    let rot = Quat::from_rotation_y(bed.yaw);
    let origin = Vec3::new(bed.pos.x, 0.0, bed.pos.y);
    let tf = |x: f32, y: f32, z: f32| origin + rot * Vec3::new(x, y, z);

    match bed.shape {
        BedShape::Rect { w, d } => {
            let hw = w * 0.5;
            let hd = d * 0.5;
            // Soil slab.
            let p = |x: f32, z: f32, y: f32| tf(x, y, z);
            b.add_quad(
                p(-hw, hd, soil_y),
                p(hw, hd, soil_y),
                p(hw, -hd, soil_y),
                p(-hw, -hd, soil_y),
                soil,
            );
            // Boxwood rim: four bars.
            let h = rim_h - y0;
            let cy = y0 + h * 0.5;
            for (cx, cz, sx, sz) in [
                (0.0, hd - rim_w * 0.5, w, rim_w),
                (0.0, -hd + rim_w * 0.5, w, rim_w),
                (-hw + rim_w * 0.5, 0.0, rim_w, d - rim_w * 2.0),
                (hw - rim_w * 0.5, 0.0, rim_w, d - rim_w * 2.0),
            ] {
                b.add_box_rot(tf(cx, cy, cz), Vec3::new(sx, h, sz), bed.yaw, boxwood);
                b.add_box_rot(
                    tf(cx, rim_h - 0.02, cz),
                    Vec3::new(sx - 0.04, 0.07, sz - 0.04),
                    bed.yaw,
                    boxwood_top,
                );
            }
            // Flowers in a jittered grid.
            let step = 0.52f32;
            let nx = ((w - rim_w * 2.0) / step).floor().max(1.0) as i32;
            let nz = ((d - rim_w * 2.0) / step).floor().max(1.0) as i32;
            let gx = (w - rim_w * 2.0) / nx as f32;
            let gz = (d - rim_w * 2.0) / nz as f32;
            for ix in 0..nx {
                for iz in 0..nz {
                    let lx = -hw + rim_w + (ix as f32 + 0.5) * gx + rng.range(-0.14, 0.14);
                    let lz = -hd + rim_w + (iz as f32 + 0.5) * gz + rng.range(-0.14, 0.14);
                    add_flower(
                        b,
                        tf(lx, 0.0, lz),
                        rng.range(0.8, 1.25),
                        &pal,
                        &mut rng,
                        leaf_a,
                        leaf_b,
                    );
                }
            }
        }
        BedShape::Round { r } => {
            b.add_disc(Vec3::new(bed.pos.x, soil_y, bed.pos.y), r, 24, soil, true);
            b.add_ring(
                Vec3::new(bed.pos.x, rim_h, bed.pos.y),
                r - rim_w,
                r,
                24,
                boxwood_top,
                true,
            );
            add_ring_wall(b, bed.pos, r, y0, rim_h, 24, false, boxwood);
            add_ring_wall(
                b,
                bed.pos,
                r - rim_w,
                y0,
                rim_h,
                24,
                true,
                shade(boxwood, 0.88),
            );
            // Flowers on concentric rings + fill.
            let step = 0.52f32;
            let n = ((r - rim_w) / step).floor().max(1.0) as i32;
            let mut k = 0;
            for iz in -n..=n {
                for ix in -n..=n {
                    let lx = (ix as f32 + 0.5 * ((iz & 1) as f32)) * step + rng.range(-0.12, 0.12);
                    let lz = (iz as f32 + 0.25) * step + rng.range(-0.12, 0.12);
                    if (lx * lx + lz * lz).sqrt() + 0.2 > r - rim_w {
                        continue;
                    }
                    k += 1;
                    add_flower(
                        b,
                        tf(lx, 0.0, lz),
                        rng.range(0.8, 1.25),
                        &pal,
                        &mut rng,
                        leaf_a,
                        leaf_b,
                    );
                }
            }
            let _ = k;
        }
        BedShape::Ring { inner, outer } => {
            b.add_ring(
                Vec3::new(bed.pos.x, soil_y, bed.pos.y),
                inner,
                outer,
                36,
                soil,
                true,
            );
            for (r_in, r_out) in [(inner, inner + rim_w), (outer - rim_w, outer)] {
                b.add_ring(
                    Vec3::new(bed.pos.x, rim_h, bed.pos.y),
                    r_in,
                    r_out,
                    36,
                    boxwood_top,
                    true,
                );
                add_ring_wall(b, bed.pos, r_out, y0, rim_h, 36, false, boxwood);
                add_ring_wall(b, bed.pos, r_in, y0, rim_h, 36, true, shade(boxwood, 0.88));
            }
            let r_mid = (inner + outer) * 0.5;
            let r_lo = inner + rim_w + 0.16;
            let r_hi = (outer - rim_w - 0.16).max(r_lo);
            let circumference = TAU * r_mid;
            let n = (circumference / 0.46).floor().max(6.0) as i32;
            for k in 0..n {
                let a = k as f32 / n as f32 * TAU;
                let rr = rng.range(r_lo, r_hi);
                let lx = a.cos() * rr;
                let lz = a.sin() * rr;
                add_flower(
                    b,
                    tf(lx, 0.0, lz),
                    rng.range(0.85, 1.25),
                    &pal,
                    &mut rng,
                    leaf_a,
                    leaf_b,
                );
            }
        }
    }
}

fn add_flower(
    b: &mut MeshBuilder,
    base: Vec3,
    scale: f32,
    pal: &[Color],
    rng: &mut Rng,
    leaf_a: Color,
    leaf_b: Color,
) {
    let y = 0.2;
    let leaf_col = mix(leaf_a, leaf_b, rng.unit());
    // Leafy clump.
    let clump = base + Vec3::new(0.0, y + 0.07 * scale, 0.0);
    b.add_octahedron(clump, 0.19 * scale, 0.12 * scale, leaf_col);
    // A few flowers per clump (1-3 stems).
    let count = 1 + rng.index(3);
    for j in 0..count {
        let off_ang = rng.range(0.0, TAU);
        let off_r = if j == 0 { 0.03 } else { rng.range(0.1, 0.2) };
        let hh = 0.14 + 0.1 * rng.unit() + if j == 0 { 0.05 } else { 0.0 };
        let c = *rng.pick(pal);
        let pos = clump + Vec3::new(off_ang.cos() * off_r, hh * scale, off_ang.sin() * off_r);
        // Stem.
        b.add_octahedron(
            clump
                + Vec3::new(
                    (pos.x - clump.x) * 0.5,
                    hh * 0.45 * scale,
                    (pos.z - clump.z) * 0.5,
                ),
            0.035 * scale,
            hh * 0.55 * scale,
            leaf_a,
        );
        // Blossom.
        let r = (0.115 + 0.04 * rng.unit()) * scale;
        b.add_octahedron(pos, r, r * 0.8, c);
        // Bright centre.
        b.add_octahedron(
            pos + Vec3::new(0.0, r * 0.55, 0.0),
            r * 0.38,
            r * 0.3,
            mix(c, Color::WHITE, 0.65),
        );
    }
}

/// Unused helper kept for parity with other builders (mix of colours for copper).
#[allow(dead_code)]
fn _copper_tint(c: Color) -> Color {
    mix(c, hex(0x000000), 0.1)
}

// ---------------------------------------------------------------------------
// Statues (parks, square, retail plaza)
// ---------------------------------------------------------------------------

/// Park statue: stone pedestal + obelisk or abstract bronze figure.
fn add_statue(b: &mut MeshBuilder, s: &StatueSpec) {
    let stone = hex(0xb9b2a2);
    let bronze = hex(0x4a5a4e);
    let mut proto = MeshBuilder::new();
    // Pedestal.
    proto.add_box(Vec3::new(0.0, 0.7, 0.0), Vec3::new(1.9, 1.4, 1.9), stone);
    proto.add_box(
        Vec3::new(0.0, 1.45, 0.0),
        Vec3::new(2.2, 0.14, 2.2),
        shade(stone, 0.9),
    );
    match s.kind {
        StatueKind::Obelisk => {
            // Square tapered shaft + sphere on top.
            proto.add_frustum(Vec3::new(0.0, 1.5, 0.0), 0.55, 0.26, 4.6, 4, bronze, true);
            proto.add_blob(
                Vec3::new(0.0, 6.35, 0.0),
                Vec3::splat(0.42),
                7,
                bronze,
                shade(bronze, 1.3),
                6,
                8,
                0.05,
            );
        }
        StatueKind::Figure => {
            // Abstract humanoid: tapered body, outstretched arms, head.
            proto.add_frustum(Vec3::new(0.0, 1.5, 0.0), 0.42, 0.3, 2.6, 6, bronze, true);
            proto.add_box(Vec3::new(0.0, 4.3, 0.0), Vec3::new(1.6, 0.26, 0.3), bronze);
            proto.add_blob(
                Vec3::new(0.0, 4.85, 0.0),
                Vec3::splat(0.34),
                11,
                bronze,
                shade(bronze, 1.3),
                6,
                8,
                0.05,
            );
        }
    }
    let m = Mat4::from_rotation_translation(
        Quat::from_rotation_y(s.yaw),
        Vec3::new(s.pos.x, 0.0, s.pos.y),
    );
    b.append_transformed(&proto, m);
}

// ---------------------------------------------------------------------------
// Slum junk (rusty garages, dumpsters, garbage heaps)
// ---------------------------------------------------------------------------

fn add_junk(b: &mut MeshBuilder, j: &JunkSpec) {
    let mut rng = Rng::new((j.seed as u64) ^ 0xD00D_5EED);
    let mut proto = MeshBuilder::new();
    match j.kind {
        JunkKind::Garage => {
            let rust = hex(*rng.pick(&[0x8a4a2e, 0x6e3f28, 0x7d5238, 0x5c4a3a]));
            proto.add_box(Vec3::new(0.0, 1.2, 0.0), Vec3::new(4.0, 2.4, 5.5), rust);
            proto.add_box(
                Vec3::new(0.0, 2.5, 0.0),
                Vec3::new(4.3, 0.2, 5.8),
                shade(rust, 0.8),
            );
            // Door on the front (+Z) and rust patches.
            proto.add_box(
                Vec3::new(0.0, 1.0, 2.78),
                Vec3::new(3.0, 2.0, 0.08),
                shade(rust, 0.65),
            );
            for _ in 0..3 {
                proto.add_box(
                    Vec3::new(rng.range(-1.6, 1.6), rng.range(0.4, 2.0), 2.76),
                    Vec3::new(rng.range(0.4, 1.0), rng.range(0.3, 0.8), 0.06),
                    shade(rust, rng.range(0.5, 0.75)),
                );
            }
        }
        JunkKind::Dumpster => {
            let c = hex(*rng.pick(&[0x3a5a3a, 0x2f4a5a, 0x4a4a3a]));
            proto.add_box(Vec3::new(0.0, 0.65, 0.0), Vec3::new(2.0, 1.3, 1.2), c);
            proto.add_box(
                Vec3::new(0.0, 1.38, -0.1),
                Vec3::new(2.1, 0.12, 1.3),
                shade(c, 0.8),
            );
            for sx in [-0.7f32, 0.7] {
                proto.add_cylinder(Vec3::new(sx, 0.0, 0.45), 0.12, 0.24, 6, hex(0x222222));
            }
        }
        JunkKind::Dump => {
            // Garbage heap: dark blobs + scattered boxes.
            let n = rng.range_i32(3, 5);
            for i in 0..n {
                let r = rng.range(0.7, 1.5);
                proto.add_blob(
                    Vec3::new(rng.range(-1.2, 1.2), r * 0.5, rng.range(-1.2, 1.2)),
                    Vec3::new(r, r * 0.7, r),
                    (j.seed.wrapping_add(i as u32)).wrapping_mul(97),
                    hex(0x2e2a26),
                    hex(0x4a423a),
                    5,
                    6,
                    0.35,
                );
            }
            for _ in 0..4 {
                proto.add_box(
                    Vec3::new(rng.range(-1.8, 1.8), 0.15, rng.range(-1.8, 1.8)),
                    Vec3::new(rng.range(0.3, 0.7), 0.3, rng.range(0.3, 0.7)),
                    hex(*rng.pick(&[0x5a5048, 0x6a5a48, 0x4a4a44])),
                );
            }
        }
    }
    let m = Mat4::from_rotation_translation(
        Quat::from_rotation_y(j.yaw),
        Vec3::new(j.pos.x, 0.0, j.pos.y),
    );
    b.append_transformed(&proto, m);
}
