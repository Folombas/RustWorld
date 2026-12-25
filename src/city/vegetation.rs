//! Procedural trees and bushes.
//!
//! For every (species, variant) we build one prototype `MeshBuilder` in local
//! space. Trees from the plan are then merged into 64 m spatial chunks using
//! `append_transformed`, so the whole city's greenery is drawn with a few
//! dozen draw calls while still casting shadows.

use bevy::prelude::*;
use std::collections::HashMap;
use std::f32::consts::TAU;

use crate::city::materials::CityMaterials;
use crate::city::mesh_builder::MeshBuilder;
use crate::plan::*;
use crate::util::color::{hex, mix, palette::*, shade};
use crate::util::rng::Rng;

const CHUNK_SIZE: f32 = 64.0;

pub fn spawn_vegetation(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mats: Res<CityMaterials>,
    plan: Res<CityPlan>,
    root: Res<crate::island::CityRoot>,
) {
    // ---- Prototypes ----------------------------------------------------------
    let protos = [
        (TreeKind::Lush, (0..4).map(build_lush).collect::<Vec<_>>()),
        (
            TreeKind::Poplar,
            (0..2).map(build_poplar).collect::<Vec<_>>(),
        ),
        (TreeKind::Fruit, (0..2).map(build_fruit).collect::<Vec<_>>()),
        (TreeKind::Bush, (0..2).map(build_bush).collect::<Vec<_>>()),
    ];

    let mut chunks: HashMap<(i32, i32), MeshBuilder> = HashMap::new();

    for tree in &plan.trees {
        // Keep the procedural low-poly greenery inside the city plateau; the surrounding
        // island is forested with the donor's Blender trees (see `island::environment`).
        if tree.pos.x.abs() > 262.0 || tree.pos.y < -205.0 || tree.pos.y > 205.0 {
            continue;
        }
        let proto = protos
            .iter()
            .find(|(k, _)| *k == tree.kind)
            .and_then(|(_, v)| v.get(tree.variant as usize % v.len()))
            .unwrap_or(&protos[0].1[0]);

        // Deterministic pseudo-random yaw from the position bits.
        let h = tree.pos.x.to_bits()
            ^ tree.pos.y.to_bits().rotate_left(13)
            ^ ((tree.variant as u32) << 7);
        let yaw = (h % 6283) as f32 / 1000.0;
        let scale = tree.scale;
        let y = match tree.kind {
            TreeKind::Bush => 0.06,
            _ => 0.02,
        };
        let mat = Mat4::from_scale_rotation_translation(
            Vec3::splat(scale),
            Quat::from_rotation_y(yaw),
            Vec3::new(tree.pos.x, y, tree.pos.y),
        );
        let key = (
            (tree.pos.x / CHUNK_SIZE).floor() as i32,
            (tree.pos.y / CHUNK_SIZE).floor() as i32,
        );
        chunks
            .entry(key)
            .or_default()
            .append_transformed(proto, mat);
    }

    for ((cx, cz), chunk) in chunks {
        if chunk.is_empty() {
            continue;
        }
        commands.spawn((
            Name::new(format!("Trees_{cx}_{cz}")),
            Mesh3d(meshes.add(chunk.build())),
            MeshMaterial3d(mats.matte.clone()),
            ChildOf(root.0),
        ));
    }
}

// ---------------------------------------------------------------------------
// Prototype builders (local space: origin at ground, ~1.0 nominal scale)
// ---------------------------------------------------------------------------

fn leaf_palette(kind: TreeKind) -> (Color, Color) {
    match kind {
        TreeKind::Lush => (hex(0x2f6d2b), hex(0x78b245)),
        TreeKind::Poplar => (hex(0x2b6437), hex(0x62a052)),
        TreeKind::Fruit => (hex(0x3f7f30), hex(0x8fc04e)),
        TreeKind::Bush => (hex(0x346c2d), hex(0x6ca544)),
    }
}

fn build_lush(variant: u8) -> MeshBuilder {
    let mut b = MeshBuilder::new();
    let trunk = TRUNK;
    let trunk_dark = TRUNK_DARK;
    let (c_bot, c_top) = leaf_palette(TreeKind::Lush);
    let v = variant % 4;
    let seed = 17 + v as u32 * 31;

    // Trunk with root flare and a slight taper.
    let trunk_h = match v {
        1 => 3.6,
        2 => 2.9,
        _ => 3.3,
    };
    b.add_frustum(Vec3::ZERO, 0.5, 0.34, 0.5, 9, trunk_dark, true);
    b.add_frustum(
        Vec3::new(0.0, 0.45, 0.0),
        0.32,
        0.2,
        trunk_h,
        9,
        trunk,
        true,
    );
    // Two main boughs.
    let bough = mix(trunk, trunk_dark, 0.35);
    b.add_frustum(
        Vec3::new(0.0, trunk_h - 0.25, 0.0),
        0.19,
        0.1,
        1.7,
        7,
        bough,
        true,
    );
    // Blobs: (x, y, z, rx, ry, rz, shade_mix)
    let blobs: &[(f32, f32, f32, f32, f32, f32)] = match v {
        0 => &[
            (0.0, 5.1, 0.0, 2.7, 2.25, 2.7),
            (1.55, 4.45, 0.6, 1.75, 1.5, 1.75),
            (-1.45, 4.6, -0.65, 1.85, 1.6, 1.85),
            (0.25, 6.35, 0.15, 1.65, 1.45, 1.65),
            (-0.4, 4.45, 1.55, 1.45, 1.25, 1.45),
        ],
        1 => &[
            (0.0, 6.0, 0.0, 2.3, 2.6, 2.3),
            (1.35, 5.15, 0.35, 1.6, 1.55, 1.6),
            (-1.25, 5.3, -0.45, 1.6, 1.5, 1.6),
            (0.1, 4.35, 0.9, 1.55, 1.25, 1.55),
            (0.0, 7.75, 0.0, 1.3, 1.25, 1.3),
        ],
        2 => &[
            (0.0, 4.45, 0.0, 3.0, 1.85, 3.0),
            (2.1, 4.1, 0.85, 1.65, 1.35, 1.65),
            (-2.05, 4.2, -0.55, 1.7, 1.4, 1.7),
            (-0.2, 5.5, -0.9, 1.75, 1.45, 1.75),
            (0.6, 4.15, 2.15, 1.45, 1.15, 1.45),
        ],
        _ => &[
            (-1.15, 5.3, 0.0, 2.25, 2.05, 2.25),
            (1.45, 5.6, 0.25, 2.15, 2.2, 2.15),
            (0.15, 4.35, -0.3, 2.45, 1.6, 2.45),
            (-0.85, 7.05, -0.1, 1.5, 1.35, 1.5),
            (1.75, 7.25, 0.1, 1.4, 1.3, 1.4),
        ],
    };
    for (i, &(x, y, z, rx, ry, rz)) in blobs.iter().enumerate() {
        let tint = match i % 3 {
            0 => 1.0,
            1 => 0.93,
            _ => 1.06,
        };
        b.add_blob(
            Vec3::new(x, y, z),
            Vec3::new(rx, ry, rz),
            seed + i as u32 * 13,
            shade(c_bot, tint),
            shade(c_top, tint),
            8,
            11,
            0.2,
        );
    }
    b
}

fn build_poplar(variant: u8) -> MeshBuilder {
    let mut b = MeshBuilder::new();
    let (c_bot, c_top) = leaf_palette(TreeKind::Poplar);
    let v = variant % 2;
    let (k, seed) = if v == 0 {
        (1.0f32, 211u32)
    } else {
        (0.86, 307)
    };
    let c_top = shade(c_top, 0.95);

    b.add_frustum(Vec3::ZERO, 0.32, 0.26, 0.35, 8, TRUNK_DARK, true);
    b.add_frustum(Vec3::new(0.0, 0.3, 0.0), 0.24, 0.15, 2.5, 8, TRUNK, true);

    let blobs: &[(f32, f32, f32, f32, f32, f32)] = &[
        (0.0, 2.9, 0.0, 1.22, 1.55, 1.22),
        (0.0, 4.75, 0.0, 1.2, 2.3, 1.2),
        (0.0, 6.75, 0.0, 0.86, 1.75, 0.86),
        (0.0, 8.0, 0.0, 0.5, 1.05, 0.5),
    ];
    for (i, &(x, y, z, rx, ry, rz)) in blobs.iter().enumerate() {
        b.add_blob(
            Vec3::new(x, y * k, z),
            Vec3::new(rx * k, ry * k, rz * k),
            seed + i as u32 * 17,
            c_bot,
            c_top,
            8,
            9,
            0.14,
        );
    }
    b
}

fn build_fruit(variant: u8) -> MeshBuilder {
    let mut b = MeshBuilder::new();
    let (c_bot, c_top) = leaf_palette(TreeKind::Fruit);
    let v = variant % 2;
    let seed = 401 + v as u32 * 29;
    let k = if v == 0 { 1.0f32 } else { 0.88 };

    // Gnarled short trunk.
    b.add_frustum(Vec3::ZERO, 0.3, 0.22, 0.35, 8, TRUNK_DARK, true);
    b.add_frustum(Vec3::new(0.0, 0.3, 0.0), 0.2, 0.16, 1.55, 8, TRUNK, true);
    b.add_frustum(Vec3::new(0.12, 1.2, 0.05), 0.11, 0.06, 1.2, 6, TRUNK, true);
    b.add_frustum(Vec3::new(-0.12, 0.9, -0.08), 0.1, 0.06, 1.1, 6, TRUNK, true);

    let blobs: &[(f32, f32, f32, f32, f32, f32)] = if v == 0 {
        &[
            (0.0, 3.05, 0.0, 1.8, 1.5, 1.8),
            (1.05, 2.55, 0.4, 1.15, 0.95, 1.15),
            (-0.95, 2.7, -0.45, 1.2, 1.0, 1.2),
            (0.05, 3.95, 0.1, 1.05, 0.85, 1.05),
        ]
    } else {
        &[
            (0.0, 3.1, 0.0, 1.6, 1.65, 1.6),
            (0.9, 2.6, -0.5, 1.1, 1.0, 1.1),
            (-0.85, 2.75, 0.55, 1.1, 0.95, 1.1),
            (0.1, 4.2, 0.0, 0.95, 0.9, 0.95),
        ]
    };
    for (i, &(x, y, z, rx, ry, rz)) in blobs.iter().enumerate() {
        b.add_blob(
            Vec3::new(x * k, y * k, z * k),
            Vec3::new(rx * k, ry * k, rz * k),
            seed + i as u32 * 11,
            c_bot,
            c_top,
            7,
            9,
            0.18,
        );
    }

    // Fruit: small octahedra on the crown surface, more visible on the sunny side.
    let mut rng = Rng::new(seed as u64);
    let fruit_col = if v == 0 { hex(0xd9382e) } else { hex(0xf0a52e) };
    let fruit_col2 = if v == 0 { hex(0xf26a4b) } else { hex(0xf7c948) };
    for _ in 0..16 {
        let lat = rng.range(-0.45, 0.95);
        let lon = rng.range(0.0, TAU);
        let cl = (1.0 - lat * lat).max(0.0).sqrt();
        let r = rng.range(0.92, 1.06);
        let c = if rng.chance(0.5) {
            fruit_col
        } else {
            fruit_col2
        };
        let p = Vec3::new(
            cl * lon.cos() * 1.72 * k * r,
            (3.05 + lat * 1.42) * k,
            cl * lon.sin() * 1.72 * k * r,
        );
        b.add_octahedron(p, 0.115, 0.12, c);
    }
    b
}

fn build_bush(variant: u8) -> MeshBuilder {
    let mut b = MeshBuilder::new();
    let (c_bot, c_top) = leaf_palette(TreeKind::Bush);
    let v = variant % 2;
    let seed = 601 + v as u32 * 23;
    let blobs: &[(f32, f32, f32, f32, f32, f32)] = if v == 0 {
        &[
            (0.0, 0.62, 0.0, 1.0, 0.72, 1.0),
            (0.62, 0.5, 0.3, 0.72, 0.56, 0.72),
            (-0.55, 0.48, -0.3, 0.68, 0.52, 0.68),
        ]
    } else {
        &[
            (0.0, 0.55, 0.0, 0.9, 0.62, 0.9),
            (-0.5, 0.45, 0.45, 0.62, 0.5, 0.62),
            (0.52, 0.52, -0.35, 0.7, 0.6, 0.7),
            (0.1, 0.95, 0.1, 0.55, 0.45, 0.55),
        ]
    };
    for (i, &(x, y, z, rx, ry, rz)) in blobs.iter().enumerate() {
        b.add_blob(
            Vec3::new(x, y, z),
            Vec3::new(rx, ry, rz),
            seed + i as u32 * 9,
            c_bot,
            c_top,
            7,
            9,
            0.22,
        );
    }
    // A couple of tiny blossoms on variant 1 for colour.
    if v == 1 {
        let mut rng = Rng::new(777);
        for _ in 0..7 {
            let a = rng.range(0.0, TAU);
            let rr = rng.range(0.35, 0.8);
            let p = Vec3::new(a.cos() * rr, rng.range(0.65, 0.95), a.sin() * rr);
            b.add_octahedron(p, 0.075, 0.07, hex(0xf1e3ef));
        }
    }
    b
}

/// Suppress an unused import warning for palette helpers kept for future species.
#[allow(dead_code)]
fn _keep(c: Color) -> Color {
    let _ = &HEDGE;
    let _ = &SOIL;
    c
}
